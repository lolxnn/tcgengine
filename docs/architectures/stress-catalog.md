# Stress catalog (K0)

> A frozen record from 2026-11-17, still in use: the tests in `crates/tcg-harness/tests/it/k3.rs`
> and `k4*.rs` take their expected results from these traces, and CR notes cite its findings
> (S1–S15). The IR snippets are as written then and aren't kept in step with the language; the
> cards themselves are in `cards/oracle/` (`cards/sets/stress.tsv`).

Status: **K0 deliverable 2** of `docs/architectures/v0.5.md` (§9.3). Each entry is written in IR v2
(`docs/architectures/ir-v2.md`) and traced on paper through the v0.5 kernel. The verdict says
whether the card needs only **vocabulary** (prelude or IR forms) or a **mechanism** (something
v0.5 doesn't have). A mechanism finding means the design is wrong: v0.5 is fixed, not the card
(§9.3). Findings are numbered S1–S15 (§1) and applied to v0.5 and IR v2 in the same change.

Sources, all checked in:
- Oracle text: `cards/raw/<slug>--<oracle_id>.txt` (M12, plus 38 cards imported from Scryfall
  for this catalog; list in `cards/sets/stress.tsv`).
- Rulings: `cards/rulings/<slug>--<oracle_id>.txt` (Scryfall rulings API, fetched 2026-11-17).
  Rulings are quoted by card and date; they are the expected results of the traces.
- Rules: `cargo cr show <rule>` (CR effective Nov 6, 2026).

Two catalog cards are **invented test cards** (no Oracle ID), used only for the termination
entries (C41).

Trace notation: `B#` is an event batch, `D:` a decision (`Decide`), `R:` a replacement or
prevention step, `L#` a layer, `T:` trigger matching.

---

## 1. Findings

| # | Finding | Kind | Found by | Change |
|---|---|---|---|---|
| S1 | **Trigger modifiers.** "Triggers an additional time" (603.2d) and "don't cause abilities to trigger" change trigger matching itself. v0.5 has no hook there. | mechanism | C29 Panharmonicon, Torpor Orb | v0.5 §5.5.1: new rule kind `TriggerMod { applies: EventPattern + ability filter, modify: Suppress | Additional(n) }`, applied in §5.3.2 step 8. Suppression first; then each instance triggers `1 + Σ additional` times (Panharmonicon ruling: two Panharmonicons → three times). |
| S2 | **`applied` is per event branch, not per lineage.** Two Thought Reflections give four draws (ruling 2020-08-07): the second applies to *each* of the two draws the first produced. A lineage-wide `applied` set would give three. | precision | C10 | v0.5 §5.3.3: `applied` is inherited down the replacement tree; siblings don't share it. |
| S3 | **Used-up effects.** "The next time … this turn" shields (615.8, 609.7, 701.19a regeneration, Words of Wind) end when they apply; "prevent the next N damage" shields (615.7) lose amount as they apply. v0.5's four lifetimes don't cover this. | mechanism | C13, C14, C16 | v0.5 §5.5.4: fifth lifetime **Used up** (`:next-time`, with optional `:amount`), always also ending at end of turn when the text says "this turn". The Propose step commits a kernel-only `UpdateEffect` event when a shield's remaining amount changes and `EndEffect` when it is used up. |
| S4 | **"For as long as" is watched from the moment the ability is put on the stack**, not from resolution: Old Man of the Sea, Roil Elemental and Willbreaker rulings ("If you lose control of Willbreaker before its ability resolves, you won't gain control of the creature at all"). Willbreaker's ruling "Regaining control of Willbreaker won't cause you to regain control of the creature" is the citation for one-way (611.2b alone isn't). | precision | C32, C33 | v0.5 §5.5.4: a stack object whose effect has a one-way duration carries the condition; it is checked after each batch from the moment the object is put on the stack; once false, the effect will do nothing. |
| S5 | **"Enters with counters" are counters put on** (122.6): Doubling Season and Hardened Scales apply to them (rulings). | precision | C9 | v0.5 §5.3.1: an entering permanent's counters are a companion `PutCounters` event in the same batch as its `Move`, like result events, and go through replacement. |
| S6 | **Lifetimes that start later.** "Control target player during that player's next turn" (724.1) starts at a future event; 724.1a (later effects overwrite), 724.1b (skipped turns: the effect waits). | mechanism | C38 Mindslaver | v0.5 §5.5.4: recorded effects may have a start pattern (`:from PATTERN`) and are inactive until it matches. |
| S7 | **Notes accumulate.** Linked abilities triggered several times refer to all the objects (Panharmonicon ruling, 607.2a). | vocabulary | C29 | IR v2 `record` adds to a set; `recorded` returns the set. |
| S8 | **History returns objects.** Sylvan Library needs "cards in your hand drawn this turn". | vocabulary | C24 | IR v2 §7.7: `(this-turn-objects PATTERN NAME)` returns the bound objects of matching events; `this-turn` counts. |
| S9 | **Rules can affect players.** Teferi's Protection gives a player protection from everything (702.16j) and fixes their life total. | vocabulary | C18 | IR v2 §8.1: `affect` takes players as well as objects; player mods: `(protection …)`, `(life-cant-change)` (a `forbid` template). |
| S10 | **Event causes are typed.** Library of Leng doesn't apply to a discard paid as a cost (ruling 2004-10-04); Mana Reflection applies only to "tapping a permanent for mana" (ruling 2020-08-07: a mana ability with {T} in its cost), not to triggered mana abilities. Wrath's "can't be regenerated" makes regeneration shields not apply to its destructions (701.19c). | precision | C13, C17, C19 | v0.5 §5.3.3: `cause` is `Effect{source, ability} | Cost{…} | ManaAbility{source, ability, taps: bool} | TriggeredMana{…} | Procedure | Sba | Replacement`; events carry the flags their action set (`no_regenerate` on `Destroy`). |
| S11 | **Projection-diff events: controller only.** Risky Move triggers on gaining control (C6); a Scryfall search for triggers on a permanent becoming a creature or changing type found none. | precision | C6 | v0.5 §5.3.5: diff the controller only; add a field when a card needs it. |
| S12 | **Finding the new object (400.7e, 400.7f).** Angelic Destiny's "return this card to its owner's hand" finds the Aura in the graveyard after it was put there by an SBA (400.7f). | mechanism | C12 | v0.5 §5.1: every zone change records a successor link (old id → new id) in the object's LKI. Moved bindings (400.7j) and 400.7e/f lookups follow it; nothing else may. IR v2: `(new-object this)` valid only where 400.7e/f apply (checked statically from the trigger kind). |
| S13 | **"Triggers only once each turn"** needs a record of triggering. | vocabulary | C13 | v0.5 §5.3.1: kernel-only `AbilityTriggered` event (not replaceable), visible to the turn history (IR v2 §7.7); the limit is `(this-turn (ability-triggered this-ability))`. |
| S14 | **Header bindings are part of a spell's copiable state**: a copy of Fling uses the sacrificed creature's power (Reverberate ruling 2010-08-15; 707.10). | precision | C30 | v0.5 §5.7.2: targets, modes, X and cost bindings live on the stack object and are copied with it. |
| S15 | **Concession isn't an event that rules can forbid** (104.3a; Platinum Angel ruling 2004-12-01). | precision | C20 | v0.5 §5.3.1: `LoseGame` with cause `Concession` is applied by the kernel outside replacement and `forbid`. |

Confirmed by rulings, no change needed:
- the per-application layer loop with the 613.6 latch reproduces the Humility + Opalescence
  ruling (C1);
- dependency by existence (613.8a) reproduces the Urborg ruling (C2);
- the hypothetical projection (Q13) reproduces the Blood Moon ruling on enters-tapped lands (C3);
- `forbid` checked again after each replacement (D2) reproduces the Teferi's Protection ruling on
  life-gain replacements (C18);
- separate result events (Q15) reproduce the Teferi's Protection ruling on lifelink when damage
  can't be prevented (C18).

**Exit criterion.** With S1, S3, S6 and S12 added to v0.5, no catalog card needs a new mechanism.

---

## 2. Summary

| # | Cards | Exercises | Milestone | Verdict |
|---|---|---|---|---|
| C1 | Humility + Opalescence | 613.6 latch, 7b timestamps | K3 | vocabulary |
| C2 | Blood Moon + Urborg, Tomb of Yawgmoth | 305.7, 613.8a dependency | K3 | vocabulary |
| C3 | Blood Moon + Glacial Fortress | 614.12 hypothetical projection | K3 | vocabulary |
| C4 | Glacial Fortress | enters-tapped replacement | K3 | vocabulary |
| C5 | Yixlid Jailer + Think Twice | projection by zone, flashback | K3 | vocabulary |
| C6 | Mind Control, Act of Treason, Risky Move | layer 2; control-change trigger | K3–K4 | S11 |
| C7 | Phantasmal Image, Cytoshape | layer 1; copy exceptions | K3 | vocabulary |
| C8 | Overrun, then a creature enters | 611.2c fixed set | K3 | vocabulary |
| C9 | Primordial Hydra + Hardened Scales + Doubling Season | counters unit, 616.1 order | K4 | S5 |
| C10 | Thought Reflection ×2 | Draw unit, 614.5 | K4 | S2 |
| C11 | Rest in Peace + Goblin Arsonist + Oblivion Ring | rewrite, dies vs leaves | K4 | vocabulary |
| C12 | Angelic Destiny | 400.7f, 704.5m | K4 | S12 |
| C13 | Wrath of God + Cudgel Troll + Morbid Opportunist | `PerBatch`, look-back, 701.19c | K4 | S3, S10, S13 |
| C14 | Circle of Protection: Red + Harsh Judgment + Shock | 616.1 choice, 615.8 | K4 | S3 |
| C15 | Furnace of Rath + Tainted Remedy + Lifelink | damage unit, result events | K4 | vocabulary (Q15) |
| C16 | Words of Wind | replacement program with choices | K4 | S3 |
| C17 | Library of Leng + Merfolk Looter | Discard unit, effect vs cost | K4 | S10 |
| C18 | Teferi's Protection | phasing, player protection, `forbid` | K4 | S9 |
| C19 | Mana Reflection + Overgrowth during a cast | AddMana, triggered mana abilities in `Pay` | K4 | S10 |
| C20 | Platinum Angel | game rules, concession | K3 | S15 |
| C21 | Fling | cost bindings, LKI | K2 | vocabulary |
| C22 | Mana Leak | payment during resolution | K2 | vocabulary |
| C23 | Living Death | `together`, Moved set | K2 | vocabulary |
| C24 | Sylvan Library | history of objects, hidden choice | K2 | S8 |
| C25 | Doubling Chant | hidden search, collect | K2 | vocabulary |
| C26 | Smallpox | 101.4 | K2 | vocabulary |
| C27 | Pithing Needle | domain choice, legality in every zone | K3 | vocabulary |
| C28 | Thalia + Think Twice | cost projection, alternative cost | K3 | vocabulary |
| C29 | Panharmonicon + Torpor Orb + Gravedigger | trigger modifiers | K4 | S1, S7 |
| C30 | Reverberate + Fling; Redirect | CopySpell, 707.10, 115.7 | K4 | S14 |
| C31 | Sudden Shock | split second, legality | K3 | vocabulary |
| C32 | Old Man of the Sea | one-way duration, optional untap | K4 | S4 |
| C33 | Roil Elemental, Willbreaker | one-way duration of control | K4 | S4 |
| C34 | Banishing Light | 610.3 link | K4 | vocabulary |
| C35 | Cloudshift | Moved binding | K2 | vocabulary |
| C36 | Lure | requirements | K5 | vocabulary |
| C37 | Sundial of the Infinite, Time Stop | 725 | K4 | vocabulary |
| C38 | Mindslaver | decider vs. for-player | K4 | S6 |
| C39 | Benalish Veteran | AttackerDeclared | K1 | vocabulary |
| C40 | Cudgel Troll alone | regeneration (701.19a) | K4 | S3 |
| C41 | invented: mandatory loop, growing loop | limits end in a draw | K1 | vocabulary |

Not covered (gated until a card needs them): face-down (708), transform/convert (701.27–28),
designations (726, 727, 732), text-changing effects (layer 3), banding.

---

## 3. Entries

### C1. Humility + Opalescence

> **Humility**: All creatures lose all abilities and have base power and toughness 1/1.
> **Opalescence**: Each other non-Aura enchantment is a creature in addition to its other types and
> has base power and base toughness each equal to its mana value.

```lisp
; Humility
(static (affect (permanents (type creature)) (lose-all-abilities) (set-base-pt 1 1)))
; Opalescence
(static (affect (permanents (and other (type enchantment) (not (subtype aura))))
          (add-types creature)
          (set-base-pt (mana-value it) (mana-value it))))
```

Trace, Opalescence older than Humility (both mana value 4):
1. L4: candidates {Opalescence}. Apply: Humility becomes an enchantment creature. Latch
   Opalescence with affected set {Humility}.
2. L6: candidates {Humility} (its ability is still in the partial projection). Its set is
   evaluated now: all creatures, Humility included; Opalescence is not a creature. Apply: they
   lose all abilities. Latch Humility with that set. Re-instantiation removes Humility's static
   from the candidates, but the latch keeps it (613.6).
3. L7b: candidates {Opalescence (latched), Humility (latched)}. No dependency (both affected sets
   are latched). Timestamp order: Opalescence makes Humility 4/4, then Humility makes it 1/1.

Result: Humility 1/1 with no abilities; other creatures 1/1 with no abilities. With Humility older:
L7b order reverses and Humility ends 4/4. Matches the Humility ruling (2009-10-01) in both orders.
Verdict: vocabulary. `(mana-value it)`: `it` is the affected object inside `affect` (IR v2 §8.1).

### C2. Blood Moon + Urborg, Tomb of Yawgmoth

> **Blood Moon**: Nonbasic lands are Mountains.
> **Urborg**: Each land is a Swamp in addition to its other land types.

```lisp
(static (affect (permanents (and (type land) (not (supertype basic)))) (set-subtypes mountain)))
(static (affect (permanents (type land)) (add-subtypes swamp)))
```

Trace: L4 candidates {Blood Moon, Urborg}. Dependency check (613.8a): applying Blood Moon removes
Urborg's ability (305.7: rules-text abilities are lost when a basic land type is set), so Urborg's
effect depends on Blood Moon; Urborg doesn't change what Blood Moon applies to or does. Apply Blood
Moon first. Re-instantiate: Urborg's static is gone and was never latched, so it never applies.
Result: no land is a Swamp; Urborg is a Mountain. Matches the Urborg ruling (2021-03-19: "won't
turn lands into Swamps, no matter in what order those effects started to apply"). Verdict:
vocabulary; the dependency check is the trial application of v0.5 §10 risk 1.

### C3. Blood Moon + Glacial Fortress

> **Glacial Fortress**: This land enters tapped unless you control a Plains or an Island. {T}: Add
> {W} or {U}.

Trace: Fortress is played: `Move` to the battlefield proposed. Step 1 looks for ETB replacements
against the hypothetical projection (v0.5 §5.4.5): under Blood Moon the Fortress is a Mountain
without its rules-text abilities, so no enters-tapped replacement applies. It enters untapped and
taps for {R}. Matches the Blood Moon ruling (2020-08-07). Verdict: vocabulary.

### C4. Glacial Fortress alone

```lisp
(static (enters-tapped :unless (exists (permanents (and (controlled-by you)
                                                        (or (subtype plains) (subtype island)))))))
(activated (cost (tap)) (add-mana you (one-of W U)))
```

Trace: `Move` proposed; the replacement (from the Fortress itself, matched on the hypothetical
projection) checks its condition and rewrites the event with `tapped`. The second ability is a mana
ability (derived, 605.1a). Regression anchor: playable in v0.3. Verdict: vocabulary.

### C5. Yixlid Jailer + Think Twice

> **Yixlid Jailer**: Cards in graveyards lose all abilities.
> **Think Twice**: Draw a card. Flashback {2}{U}

```lisp
(static (affect (objects :in graveyard) (lose-all-abilities)))
(spell (draw you 1))
(keyword flashback (cost {2}{U}))
```

Trace: Jailer's selector ranges over graveyards, so graveyards are projected eagerly (v0.5 §5.4.6).
Think Twice in a graveyard has no abilities after L6, so flashback (a static that functions in the
graveyard, 702.34a) doesn't grant permission to cast it; `legal()` doesn't offer it. Matches the
Jailer ruling (2021-03-19: a card's own ability that allows casting from the graveyard is
stopped). Verdict: vocabulary.

### C6. Mind Control, Act of Treason, Risky Move

> **Mind Control**: Enchant creature. You control enchanted creature.
> **Risky Move**: At the beginning of each player's upkeep, that player gains control of this
> enchantment. When you gain control of this enchantment from another player, choose a creature you
> control and an opponent. Flip a coin. If you lose the flip, that opponent gains control of that
> creature.

```lisp
; Mind Control: a static, layer 2, derived lifetime
(keyword enchant creature-permanent)
(static (affect (enchanted) (control you)))
; Act of Treason: ir-v2.md Appendix A (recorded layer-2 effect until end of turn)
; Risky Move
(triggered (step-begins upkeep) (effect :forever (affect this (control active-player))))
(triggered (gains-control g (is this) :from-another)
  (choose c (permanents (and (type creature) (controlled-by you))) :by you)
  (choose-player o (opponents) :by you)
  (as won (flip-coin you))
  (if (not won) (effect :forever (affect c (control o)))))
```

Trace (Risky Move, controlled by A, B's upkeep): B1 `StepBegan(upkeep, B)`; T: Risky Move
triggers; it resolves and creates a layer-2 effect, B2 `CreateEffect`. M2 materializes the
post-batch projection; the controller diff on Risky Move (A → B) emits a synthetic
`ControlChanged{from A, to B}` (v0.5 §5.3.5); T: its second ability, now controlled by B, matches
and goes on the stack under B (603.3a). The ruling (2004-10-04) "does not target" holds: `choose`,
not `target`. The control changes are `:forever` (ruling: they don't end at end of turn or when
Risky Move leaves). Verdict: needs `gains-control` as a trigger pattern over the diff event, and
S11 (controller is the only diffed field). `flip-coin` is the prelude over the `Random` event.

### C7. Phantasmal Image, Cytoshape

> **Cytoshape**: Choose a nonlegendary creature on the battlefield. Target creature becomes a copy
> of that creature until end of turn.

```lisp
; Phantasmal Image: ir-v2.md Appendix A
; Cytoshape
(spell (target t creature-permanent)
  (choose c (permanents (and (type creature) (not (supertype legendary)))) :by you)
  (effect :end-of-turn (affect t (copy-of c))))
```

Trace (Cytoshape on a creature pumped +3/+3 earlier this turn, copying Grizzly Bears): resolution
chooses `c` (ruling 2006-05-01: chosen on resolution, not targeted). A recorded L1 effect with a
later timestamp. L1: `t`'s copiable values become those of `c` (including copy effects on `c`, not
other effects or counters); L7c: the earlier pump still applies → 5/5 Grizzly Bears (ruling). Ends in
cleanup (514.2). Phantasmal Image: `as-enters` + `become-copy` with exceptions; the exceptions are
part of the copiable values (707.9b), so a copy of the Image is also an Illusion with the trigger.
Verdict: vocabulary.

### C8. Overrun, then a creature enters

Trace: Overrun resolves; its recorded effect fixes its affected set on resolution (611.2c). A
creature entering later is not in the set: no +3/+3, no trample. Verdict: vocabulary.

### C9. Primordial Hydra + Hardened Scales + Doubling Season

> **Hardened Scales**: If one or more +1/+1 counters would be put on a creature you control, that
> many plus one +1/+1 counters are put on it instead.
> **Doubling Season**: If an effect would create one or more tokens under your control, it creates
> twice that many of those tokens instead. If an effect would put one or more counters on a
> permanent you control, it puts twice that many of those counters on that permanent instead.

```lisp
; Hardened Scales
(static (replace (counters-put x (and (type creature) (controlled-by you)) +1/+1)
          (modify amount (+ (event-amount) 1))))
; Doubling Season
(static (replace (tokens-created :under you) (modify count (* (event-count) 2))))
(static (replace (counters-put x (controlled-by you) any :cause effect)
          (modify amount (* (event-amount) 2))))
```

Trace (Hydra cast with X = 2): resolution proposes B1 = {`Move` Hydra → battlefield}. The Hydra's
enters-with-counters replacement adds a companion `PutCounters(Hydra, +1/+1, 2)` to B1 (S5; 122.6).
R on the companion: Hardened Scales and Doubling Season both apply. D: their controller chooses the
order (616.1e; Hardened Scales ruling 2023-09-01) → (2+1)·2 = 6 or 2·2+1 = 5. Each applies once
(614.5). Upkeep: "double the counters" (701.10e) proposes `PutCounters(n)`, same replacements.
Doubling Season and tokens: `CreateTokens` count ×2; everything the effect specifies applies to all
tokens (ruling 2024-11-08). Verdict: S5.

### C10. Thought Reflection ×2

> **Thought Reflection**: If you would draw a card, draw two cards instead.

```lisp
(static (replace (draws you) (instead (draw you 2))))
```

Trace: one draw D proposed. R: two Thought Reflections apply; D: choose TR1. D is replaced by the
program `draw 2`, proposing D1, D2, each inheriting `applied = {TR1}`. R on D1: TR2 applies (TR1
can't, 614.5) → D1a, D1b with `applied = {TR1, TR2}`. Same for D2. Four draws. Matches the ruling
(2020-08-07: four times the original number). Verdict: S2: if `applied` were shared across the
whole lineage, TR2 applied on D1 would block it on D2 and give three.

### C11. Rest in Peace + Goblin Arsonist + Oblivion Ring

> **Rest in Peace**: When this enchantment enters, exile all graveyards. If a card or token would be
> put into a graveyard from anywhere, exile it instead.

```lisp
(triggered (enters e (is this)) (exile (objects :in graveyard)))
(static (replace (moves x any :to graveyard) (modify to exile)))
```

Trace: Shock destroys Goblin Arsonist (SBA, `Destroy` lowered to `Move` → graveyard). R: Rest in
Peace rewrites the destination to exile. Applied: the Arsonist is exiled, not put into a graveyard,
so its "dies" ability doesn't trigger (ruling 2018-03-16). Oblivion Ring destroyed: its
leaves-the-battlefield ability matches any destination and triggers (look-back). Rest in Peace
destroyed by a spell: its own replacement applies to its own move (matched before `apply`), then
the spell goes to the graveyard normally (ruling 2018-03-16). A discarded card is still discarded
(madness-style triggers see `Discard`), only its destination changes (ruling). Verdict: vocabulary.

### C12. Angelic Destiny

> Enchant creature. Enchanted creature gets +4/+4, has flying and first strike, and is an Angel in
> addition to its other types. When enchanted creature dies, return this card to its owner's hand.

```lisp
(keyword enchant creature-permanent)
(static (affect (enchanted) (modify-pt 4 4) (add-ability (keyword flying))
          (add-ability (keyword first-strike)) (add-subtypes angel)))
(triggered (dies d (is (enchanted))) (move (new-object this) :to hand))
```

Trace: the creature dies (B1); T: the Aura's ability triggers (the Aura is still on the battlefield).
SBA 704.5m puts the Aura into the graveyard (B2), a new object. On resolution, `this` alone would be
the old Aura object. 400.7f lets this ability find the new object because the Aura went to the
graveyard as an SBA for not being attached. With the successor link recorded at B2 (S12), `(new-object
this)` is the card in the graveyard; if it left the graveyard before resolution, the link is stale
and nothing happens (ruling 2011-09-22). Verdict: S12.

### C13. Wrath of God + Cudgel Troll + Morbid Opportunist

> **Wrath of God**: Destroy all creatures. They can't be regenerated.
> **Morbid Opportunist**: Whenever one or more other creatures die, draw a card. This ability
> triggers only once each turn.

```lisp
; Wrath of God
(spell (destroy (permanents (type creature)) :no-regenerate))         ; 701.19c
; Morbid Opportunist
(triggered (one-or-more (dies d (and other (type creature))))
  :if (= (this-turn (ability-triggered this-ability)) 0)
  (draw you 1))
```

Trace: the Troll has a regeneration shield (C40). B1 = {`Destroy` × each creature, flag
`no_regenerate`}. R: the shield's pattern excludes flagged events (701.19c: "they cause regeneration
shields to not be applied"), so the shield stays unused and the Troll is destroyed. Applied: all
die together. T: look-back (603.10a) uses the pre-batch listener index, so Morbid Opportunist,
dying in the same batch, still triggers once for the batch (ruling 2024-11-08). The once-per-turn
check reads the kernel-only `AbilityTriggered` history event (S13). Verdict: S3 (the shield is
used up), S10 (`no_regenerate` flag), S13.

### C14. Circle of Protection: Red + Harsh Judgment + Shock

> **Circle of Protection: Red**: {1}: The next time a red source of your choice would deal damage to
> you this turn, prevent that damage.
> **Harsh Judgment**: As this enchantment enters, choose a color. If an instant or sorcery spell of
> the chosen color would deal damage to you, it deals that damage to its controller instead.

```lisp
; Circle of Protection: Red
(activated (cost {1})
  (choose s (sources (color red)) :by you)                            ; 609.7a, chosen on resolution
  (effect (:next-time :this-turn)
    (prevent (dealt-damage :source x (is s) :to r (is you)))))         ; 615.8: the whole instance
; Harsh Judgment
(static (as-enters (choose-value c color :by you) (record chosen c :on this)))
(static (replace (dealt-damage :source x (and (in-zone stack) (or (type instant) (type sorcery))
                                              (color (recorded this chosen)))
                               :to r (is you))
          (modify to (controller-of x))))
```

Trace: you activated Circle choosing an opponent's Shock already on the stack (a spell is a legal
source, 609.7a). Shock resolves: `Damage(Shock → you, 2)`. R: two rules apply; D: you choose
(616.1e).
- Prevent first: the instance is prevented; the shield is used up (`EndEffect`); Harsh Judgment has
  nothing left to modify.
- Redirect first: the event becomes `Damage(Shock → opponent, 2)`; re-check: the shield applies only
  to damage to you, so it stays unused; the opponent is dealt 2.

Verdict: S3. Circle's ruling (2004-10-04): it can be activated with no damage pending; the shield
waits for the next instance this turn.

### C15. Furnace of Rath + Tainted Remedy + Lifelink

> **Furnace of Rath**: If a source would deal damage to a permanent or player, it deals double that
> damage to that permanent or player instead.
> **Tainted Remedy**: If an opponent would gain life, that player loses that much life instead.
> **Lifelink** (Aura): Enchant creature. Enchanted creature has lifelink.

Trace: the opponent's 2/2 with Lifelink attacks you, unblocked. Combat damage B1 = {`Damage(2 → you)`}.
R: Furnace doubles → 4 (division happens before doubling, ruling 2004-10-04; the source is still the
creature). Applying it adds result events (120.3) to B1: `LifeLoss(you, 4)` (120.3a) and
`LifeGain(opponent, 4)` (120.3f; the enchanted creature's controller gains, Lifelink ruling
2009-10-01). R on `LifeGain`: Tainted Remedy (you control it; the opponent would gain life) replaces
it with `LifeLoss(opponent, 4)`. Result: both lose 4. Verdict: vocabulary; this is Q15's regression
card.

### C16. Words of Wind

> {1}: The next time you would draw a card this turn, each player returns a permanent they control to
> its owner's hand instead.

```lisp
(activated (cost {1})
  (effect (:next-time :this-turn)
    (replace (draws you)
      (instead (each-player p
                 (choose c (permanents (controlled-by p)) :by p)
                 (move c :to hand))))))
```

Trace: two activations → two shields. Your draw step draw `D`: R: both apply; D: you choose one
(ruling 2004-10-04), which is used up. Its program runs as a `Program` frame above `Propose`: APNAP
choices, then one batch of moves (`together`). The moves inherit `D`'s lineage. The other shield
remains for your next draw this turn. Verdict: S3; a replacement program with choices was already in
v0.5 (§5.3.2).

### C17. Library of Leng + Merfolk Looter

> **Library of Leng**: You have no maximum hand size. If an effect causes you to discard a card,
> discard it, but you may put it on top of your library instead of into your graveyard.

```lisp
(static (affect you (no-max-hand-size)))
(static (replace (discards c you :cause effect)
          (may-modify :by you to library :position top)))
```

Trace: Looter: draw, then discard (effect): `Discard(c)` proposed; R: optional replacement; D: you
choose; the card moves to the library top, face down to everyone (not revealed, ruling). Discard
triggers still see `Discard` (ruling). A discard paid as a cost has cause `Cost` and doesn't match
(ruling: costs aren't effects). Verdict: S10.

### C18. Teferi's Protection

> Until your next turn, your life total can't change and you gain protection from everything. All
> permanents you control phase out. Exile Teferi's Protection.

```lisp
(spell
  (effect :until-your-next-turn
    (affect you (life-cant-change) (protection everything)))
  (phase-out (permanents (controlled-by you)))
  (move this :to exile))
```

Trace: phasing out is a batch with indirect phasing of attachments (702.26g); they phase in during
your untap step (502.1). An opponent's Shock can't target you (702.16j). Combat damage to you is
prevented by protection; if damage can't be prevented, the `Damage` event happens, its `LifeLoss`
result is forbidden (`life-cant-change`), and lifelink's `LifeGain` for the source's controller
still happens (ruling 2017-08-25; Q15). An effect that would replace an event with you gaining life
"replaces the event with nothing" (ruling): the replacement applies, then `forbid` is checked again
(D2). Verdict: S9.

### C19. Mana Reflection + Overgrowth during a cast

> **Mana Reflection**: If you tap a permanent for mana, it produces twice as much of that mana instead.
> **Overgrowth**: Enchant land. Whenever enchanted land is tapped for mana, its controller adds an
> additional {G}{G}.

```lisp
(static (replace (adds-mana m :cause (mana-ability :taps true :controller you))
          (modify amount (* (event-amount) 2))))
(keyword enchant land)
(triggered (adds-mana m :cause (mana-ability :source (is (enchanted)) :taps true))
  (add-mana (controller-of (enchanted)) {G}{G}))
```

Trace: casting a spell, in `Pay`, you activate the enchanted Forest. `AddMana(G)` with cause
`ManaAbility{taps}`. R: Mana Reflection → GG. Applied. T: Overgrowth's triggered mana ability
resolves immediately (605.4a) inside `Pay`: `AddMana(GG)` with cause `TriggeredMana`, which Mana
Reflection doesn't match (ruling 2020-08-07). Total GGGG. If the cast is cancelled, the journal scope
rolls everything back (734). Verdict: S10.

### C20. Platinum Angel

> Flying. You can't lose the game and your opponents can't win the game.

```lisp
(keyword flying)
(static (forbid (loses-game p (is you))) (forbid (wins-game p (in (opponents)))))
```

Trace: you're at 0 life: SBA 704.5a proposes `LoseGame(you)`; forbidden. Concession: `LoseGame`
with cause `Concession` is applied outside `forbid` (104.3a; ruling 2004-12-01). A draw (including a
limit draw, v0.5 §5.12) is unaffected (ruling: draws still work). Verdict: S15.

### C21. Fling

IR: `ir-v2.md` Appendix A. Trace: the additional cost runs in the `Cast` journal scope; `c` is bound
(Moved to the graveyard). On resolution `(power c)` reads `c`'s last known information (608.2h).
Rulings (Fling): power as it last existed on the battlefield. Verdict: vocabulary.

### C22. Mana Leak

Trace: resolution: `pay` opens a `Pay` sub-procedure for the spell's controller with an option to
decline (`Decide`); if declined or unpaid, `counter s`. Payment can activate mana abilities
(605.3). Verdict: vocabulary.

### C23. Living Death

> Each player exiles all creature cards from their graveyard, then sacrifices all creatures they
> control, then puts all cards they exiled this way onto the battlefield.

```lisp
(spell
  (as ex (together (for-each p (players)
                     (exile (cards-in p graveyard (type creature))))))
  (each-player p (sacrifice (permanents (and (type creature) (controlled-by p)))))
  (move ex :to battlefield))
```

Trace: three batches, each simultaneous across players (ruling 2018-03-16). `ex` is the Moved set
of the first batch only; creatures sacrificed and then exiled by a replacement aren't in it and
don't return (ruling). Verdict: vocabulary. `as` over `together` binds the union of the Moved
results inside it.

### C24. Sylvan Library

> At the beginning of your draw step, you may draw two additional cards. If you do, choose two
> cards in your hand drawn this turn. For each of those cards, pay 4 life or put the card on top of
> your library.

```lisp
(triggered (step-begins draw :of you)
  (as did (may :by you (draw you 2)))
  (if did
    (choose two (in (this-turn-objects (draws you) c) (cards-in you hand)) :by you :count 2 :hidden)
    (for-each c two
      (as paid (pay p (cost (pay-life 4)) :by you :optional))
      (if (not paid) (move c :to library :position top)))))
```

Trace: the normal draw happens first (turn-based, 504.1); the trigger then resolves. Cards drawn
earlier this turn qualify (ruling 2022-12-08). If a draw was replaced, the choice is among the
cards actually drawn; with one drawn card, it must be chosen (ruling). No player actions happen
between drawing and choosing (ruling). Verdict: S8.

### C25. Doubling Chant

IR: `ir-v2.md` Appendix A. Trace: `search` is a hidden `choose` from your library; you may fail to
find (701.23b). All found cards enter in one batch, then the library is shuffled. Verdict:
vocabulary.

### C26. Smallpox

IR: `ir-v2.md` Appendix A. Trace: four `each-player` blocks, each with APNAP choices then one batch
(101.4). Verdict: vocabulary.

### C27. Pithing Needle

> As this artifact enters, choose a card name. Activated abilities of sources with the chosen name
> can't be activated unless they're mana abilities.

```lisp
(static (as-enters (choose-value n card-name :by you) (record chosen n :on this)))
(static (affect (objects :in any-zone :where (named (recorded this chosen)))
          (cant-activate :kind non-mana)))
```

Trace: the choice is a domain decision with a descriptor (v0.5 §5.10). The legality rule applies in
every zone (ruling 2005-06-01), so `legal()` projects candidate cards in hand and graveyards on
demand (v0.5 §5.4.6). Mana abilities stay activatable (ruling). Verdict: vocabulary.

### C28. Thalia, Guardian of Thraben + Think Twice

> **Thalia**: First strike. Noncreature spells cost {1} more to cast.

```lisp
(keyword first-strike)
(static (cost-increase (spells (not (type creature))) {1}))
```

Trace: casting Think Twice with flashback: total cost = alternative cost {2}{U} + increase {1} =
{3}{U} (601.2f; Think Twice ruling 2024-11-08); mana value unchanged. Verdict: vocabulary.

### C29. Panharmonicon + Torpor Orb + Gravedigger

> **Panharmonicon**: If an artifact or creature entering causes a triggered ability of a permanent
> you control to trigger, that ability triggers an additional time.
> **Torpor Orb**: Creatures entering don't cause abilities to trigger.

```lisp
; Panharmonicon
(static (trigger-mod (enters e (or (type artifact) (type creature)))
          :abilities-of (permanents (controlled-by you))
          (additional 1)))
; Torpor Orb
(static (trigger-mod (enters e (type creature)) :abilities-of any (suppress)))
```

Trace: Gravedigger enters with Panharmonicon only: T: its ability matches; TriggerMod gives
1 + 1 = 2 instances, each with its own targets and choices (ruling 2021-03-19). With two
Panharmonicons: three (ruling). With Torpor Orb also: suppressed first, so none (Torpor ruling:
looked at as the permanent exists on the battlefield; replacement and "as enters" abilities are
unaffected). Linked abilities triggered twice refer to all objects (Panharmonicon ruling; S7).
Verdict: **S1 (mechanism)**: v0.5 had nowhere to put this.

### C30. Reverberate + Fling; Redirect

Trace: Reverberate copies Fling on the stack: B: `CopySpell`. The copy has Fling's header bindings,
including the sacrificed creature, so it deals damage equal to that power (ruling 2010-08-15; S14).
D: the copy's controller may choose new targets (707.10c). The copy isn't cast: no `Cast` event
(ruling). Redirect: `change-targets` (115.7). Verdict: S14.

### C31. Sudden Shock

```lisp
(keyword split-second)
(spell (target t any-target) (damage this 2 t))
; prelude: split second functions only on the stack (702.61a)
(defkeyword split-second ()
  (static :zone stack
    (affect (players) (cant-cast any) (cant-activate :kind non-mana))))
```

Trace: while it's on the stack, `legal()` offers only mana abilities, special actions and passing
(ruling 2021-03-19). Triggers still trigger and go on the stack (ruling). Verdict: vocabulary (uses
S9's player `affect`).

### C32. Old Man of the Sea

> You may choose not to untap this creature during your untap step. {T}: Gain control of target
> creature with power less than or equal to this creature's power for as long as this creature
> remains tapped and that creature's power remains less than or equal to this creature's power.

```lisp
(static (replace (untaps u (is this) :cause untap-step) (may-instead :by you)))
(activated (cost (tap))
  (target t (permanents (and (type creature) (power <= (power this)))))
  (effect (:while (and (holds this tapped) (<= (power t) (power this))))
    (affect t (control you))))
```

Trace: activation puts the ability on the stack with the one-way condition attached (S4). If the
Old Man untaps before resolution, the condition fails and the effect will do nothing, even if it
taps again (ruling 2009-10-01). After resolution, the condition is checked after each batch; the
first failure commits `EndEffect`. If the Old Man leaves the battlefield it is no longer tapped
(ruling 2004-10-04); control of the Old Man itself doesn't matter (ruling). Verdict: S4.

### C33. Roil Elemental, Willbreaker

> **Willbreaker**: Whenever a creature an opponent controls becomes the target of a spell or ability
> you control, gain control of that creature for as long as you control this creature.

```lisp
(triggered (becomes-target t (and (type creature) (controlled-by (opponents)))
             :by s (controlled-by you))
  (effect (:while (holds this (controlled-by you))) (affect t (control you))))
```

Trace: the condition is watched from when the trigger is put on the stack (ruling: losing control
before resolution means no control change). Once Willbreaker leaves or changes control, the effect
ends and doesn't resume (ruling 2015-06-22). Roil Elemental: same, with "you may" on resolution and
landfall. Verdict: S4.

### C34. Banishing Light

> When this enchantment enters, exile target nonland permanent an opponent controls until this
> enchantment leaves the battlefield.

```lisp
(triggered (enters e (is this))
  (target t (permanents (and (not (type land)) (controlled-by (opponents)))))
  (exile-until t (leaves l (is this))))                                ; 610.3, prelude over Link
```

Trace: if Banishing Light has already left when the trigger resolves, the exile doesn't happen
(ruling 2025-07-25; v0.5 §5.5.4). When it leaves, the return is proposed immediately (step 4), not
as a trigger. An exiled token ceases to exist (111.7) and doesn't return (ruling). A returning Aura's
owner chooses what it enchants (303.4f). Verdict: vocabulary.

### C35. Cloudshift

> Exile target creature you control, then return that card to the battlefield under your control.

```lisp
(spell (target t (permanents (and (type creature) (controlled-by you))))
  (as x (exile t))
  (move x :to battlefield :under you))
```

Trace: `x` is Moved (400.7j); it returns as a new object, not targeted by anything that targeted
`t` (ruling 2018-03-16). A token ceases to exist in exile and `x` is stale. Verdict: vocabulary.

### C36. Lure

IR: `(keyword enchant creature-permanent)` and
`(static (affect (permanents (type creature)) (must-block (enchanted))))`.
Trace: blocker declaration is validated as a whole (509.1c): every creature able to block the
enchanted creature must, unless doing so violates a restriction; the solver maximizes obeyed
requirements. Verdict: vocabulary (K5).

### C37. Sundial of the Infinite, Time Stop

Trace: `end-turn` runs 725.1 in order: exile every object on the stack (Time Stop included; its
program keeps running to its end, ruling 2007-07-15), remove creatures from combat, skip to cleanup.
Triggers during that process go on the stack in cleanup, and another cleanup follows (514.3a;
ruling). Verdict: vocabulary.

### C38. Mindslaver

> {4}, {T}, Sacrifice Mindslaver: You control target player during that player's next turn.

```lisp
(activated (cost {4} (tap) (sacrifice m this))
  (target p (players))
  (effect (:from (turn-begins p) :until (turn-ends p)) (control-player p you)))
```

Trace: the effect is inactive until `p`'s next turn actually begins (724.1, 724.1b: skipped turns
wait); a later player-control effect overwrites it (724.1a). During that turn `Pending.decider` is
you and `for_player` is `p`; views route `p`'s hidden information to you (724.4); you can't make
`p` concede (ruling 2024-04-12) and only control the player, not their permanents (724.3). Verdict:
**S6 (mechanism)**: a lifetime that starts later.

### C39. Benalish Veteran

> Whenever this creature attacks, it gets +1/+1 until end of turn.

```lisp
(triggered (attacks a (is this)) (effect :end-of-turn (affect this (modify-pt 1 1))))
```

Regression card for `AttackerDeclared` (508.3a). Verdict: vocabulary.

### C40. Cudgel Troll

> {G}: Regenerate this creature.

Trace: resolution creates a used-up replacement (701.19a): the next time it would be destroyed this
turn, instead remove all damage, tap it, remove it from combat. Regression card for `Destroy`.
Verdict: S3 (the prelude `regenerate` uses `:next-time :this-turn`, not `:end-of-turn`).

### C41. Termination (invented test cards)

```lisp
(card "Test Bell of Rest" (types enchantment)
  (triggered (becomes-tapped x (type creature)) (untap x)))
(card "Test Bell of Waking" (types enchantment)
  (triggered (becomes-untapped x (type creature)) (tap x)))
(card "Test Spark Engine" (types enchantment)
  (triggered (enters x (token)) (create-token (token-def :subtypes (spark) :types (creature)
                                                         :colors () :pt 1 1) 1)))
```

Trace: with both Bells, tapping a creature starts a mandatory loop; players may respond, but random
agents and real players with nothing to do pass; the loop reaches `max_batches_per_turn` and the
game is a draw (v0.5 §5.12; 104.4b gives the same result). With the Spark Engine and one token, each
token creates another until `max_objects` → draw. Both are counted by the random-play harness and
expected only in these tests. Verdict: vocabulary.
