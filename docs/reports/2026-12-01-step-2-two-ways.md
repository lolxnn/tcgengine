# Step 2: one text said two ways (2026-12-01)

Master plan, phase 0, step 2. Input: `python3 -I scripts/template-cards.py --two-ways` (run 2026-12-01 after
the step 1 commit `529ebdbf`; output kept in the session scratchpad): **14 ability texts said with code of
different IR, 25 more written differently with the same IR**. The scan counts the 25 without listing them;
they were listed with a scratchpad script that reuses its own `learn()` and `same_meaning()` (the same test:
compiled IR, binding names and prelude selectors aside).

The scan only finds identical Oracle lines (step 3 will find the rest), so both lists are lower bounds.

## Summary

| | Count |
|---|---|
| Texts the scan lists as "different meaning" | 14 |
| ... of which really two meanings (one version wrong) | **0** |
| ... the same meaning, written with different IR | 8 |
| ... not one text: the code carries values printed elsewhere on the card (scan false positives) | 6 |
| Cards fixed | 0 |
| Scenarios added | 4 (`cards/scenarios/two-ways.sx`: the two equivalences that rest on the engine) |
| Left for the owner (couldn't decide) | 0 |
| Texts written differently with the same IR | 25 (5 differ only in binding names or a comment) |
| Distinct pairs of forms behind all 33 same-meaning texts | 12 (below), with a merge proposed for 9 |

No card was wrong, so nothing was fixed and no scenario had to tell two versions apart. Every judgement
below says why the two writings can't differ in a game, with the rule; where that rests on how the
engine evaluates something (a card in the hand priced as a spell; choices then one event), a scenario
checks it on both cards.

## Part 1: the 14 texts with different IR

### Same meaning, different IR (8)

**1. "Each opponent sacrifices a creature or planeswalker with the greatest mana value among creatures and
planeswalkers they control."** Flare of Malice:
`(as picked (for-each p (opponents) (choose c (… (mana-value = (max-over …))) :by p) (yield c))) (sacrifice picked)`;
Soul Shatter: `(together (for-each p (opponents) (choose d (… (mana-value >= (max-over …))) :by p) (sacrifice d)))`.
Rulings (both cards): each opponent chooses in turn order, knowing the earlier choices, "then those
permanents are sacrificed at the same time"; 101.4. The first chooses everything, then sacrifices the set
in one event; the second is `together`, whose choices are made in order and whose actions happen as one
event (its doc line, 101.4, 608.2e). `= max` and `>= max` select the same permanents. **Both right.**
Scenarios: `Soul Shatter: …`, `Flare of Malice: …` (three players; each opponent loses its greatest, the
caster nothing).

**2. "Instant and sorcery spells you cast cost {1} less to cast."** Goblin Electromancer, Stormcatch
Mentor, Archmage of Runes and 3 more: `(cost-reduction (and spell (or instant sorcery) (controlled-by you)) 1)`;
Wizards of Thay: the same without `spell`. A cost reduction only ever prices a spell being cast (601.2f);
the kernel judges it with the card as the probe (`prospective_mana_cost`), and `spell` holds for the probe
(`Pred::Spell` in `interp/eval.rs`). So `spell` is always true there. **Both right.** Scenarios:
`Goblin Electromancer: …`, `Wizards of Thay: …` (Lightning Strike, {1}{R}, cast from the hand with one
Mountain).

**3. "Other blue creatures you control get +1/+1."** Grand Architect: `(not (is this))`; Murkfiend Liege:
`other`, and a different order inside `and`. `Pred::Other` is `id != this`, `Pred::Is(This)` is
`id == this`: the same set. **Both right.**

**4. "Target player discards two cards."** Mind Rot, Unburden, Waking Nightmare: `(choose c (cards-in p hand) :by p :count 2)`;
Mind Rake: the same with `:hidden`. `:hidden` is a hint for hosts, not read by the engine (the owner's O1,
2026-12-01). **Both right** for the engine; which is the convention is a proposal (pair H below).

**5. "When ~ enters, sacrifice it unless it escaped."** Kroxa, Phlage: `(if (not (holds this (cast-via escape))) (sacrifice this))`;
Uro: `(if (holds this (not (cast-via escape))) (sacrifice this))`. The two differ only when the permanent
has left the battlefield before the trigger resolves (`holds` is false for an object that no longer
exists); then there is nothing to sacrifice (701.21a: a permanent you control; 400.7: a permanent that came
back is a new object). Rulings (Kroxa, Uro, 2020-01-24): "sacrifice it if you didn't cast it, or if it was
cast using any permission other than an escape ability": both say that. **Both right.** No scenario: the
case that separates the writings has no observable result.

**6. "Whenever another creature you control enters, ~ deals 1 damage to each opponent."** Agate
Instigator, Molten Gatekeeper vs General Kreat: only the order inside `and`. **Both right.**

**7. "~ enters tapped unless you control a Forest."** Castle Garenbrig vs Shifting Woodland: only the order
inside `and`. **Both right.**

**8. "~'s power is equal to the number of card types among cards in all graveyards and its toughness is
equal to that number plus 1."** Barrowgoyf, Pyrogoyf: `(cards-in (players) graveyard)`; Tarmogoyf:
`(objects graveyard)`. Every graveyard is a player's (404.1); a player who leaves the game takes their
cards with them (800.4a). The same set. **Both right.**

### Not one text: values printed elsewhere on the card (6)

The scan keys a block of code by one Oracle line; in these, the code also says what another line or the
card's printed numbers say, so the two cards are rightly different.

- **"Overload {1}{R}"** (Electrickery, Weapon Surge), **"Overload {3}{U}{R}"** (Chemister's Trick,
  Teleportal), **"Overload {4}{G}{G}"** (Fangs of Kalonia, Scale Up), **"Overload {6}{U}"** (Cyclonic Rift,
  March of Progress): the `(spell :via overload …)` under the keyword is each card's own overloaded text
  (702.96a-b).
- **"You may cast this card from your graveyard using its blitz ability."** Sabin, Master Monk and
  Tenacious Underdog: each repeats its own blitz cost ({2}{R}{R} and a discard; {2}{B}{B} and 2 life, as
  printed).
- **"~'s power is equal to the number of creatures you control."** Kolaghan Forerunners and Adeline: the
  printed toughness differs (\*/3, \*/4).

Proposal (tooling, not applied): the scan could skip keyword lines whose code holds a `spell :via`, and a
`cda-pt` or `may-cast :cost` whose other values come from the card; and its `same_meaning` could compare IR
with `and`/`or` operands sorted and `Not(Is(This))` read as `Other` (step 3's mechanical equivalence). With
those, this list would have been 2 texts (1, 4 or 5 depending on how far step 3 goes).

## Part 2: the 25 texts written differently with the same IR

| Text | Versions (cards) | Difference |
|---|---|---|
| Counter target spell. | `(target s (spells))` 12 (Counterspell, Cancel, …); `(target t (spells))` 3 (Saw It Coming, Ice Out, Stoic Rebuttal); `(target t (spells any))` 1 (Force of Will) | name; pair C |
| Destroy target creature. | `(permanents creature)` 10 (Ajani's Response, Eviscerate, …); `creature-permanent` 3 (Murder, Fell, Murderous Cut) | pair A |
| Flashback {1}{U} | field 2 (Feeling of Dread, Dream Twist); keyword 1 (Otherworldly Gaze) | pair B |
| Flashback {2}{G} | field 1 (Gnaw to the Bone); keyword 1 (Moment's Peace) | pair B |
| Flashback {2}{R} | field 2 (Rally the Peasants, Faithless Looting); keyword 2 (Strike It Rich, Seize the Day) | pair B |
| Flashback {2}{U} | field 2 (Desperate Ravings, Think Twice); keyword 1 (Echo of Eons) | pair B |
| Flashback {3}{R} | field 3 (Nightbird's Clutches, Engulfing Flames, Geistflame); keyword 1 (Abandon the Post) | pair B |
| Flashback {4}{R} | keyword 3 (Firebolt, Sorceress's Schemes, Tome Blast); field 1 (Past in Flames) | pair B |
| Flashback {4}{R}{R} | keyword 2 (Bulk Up, Bash to Bits); field 1 (Rolling Temblor) | pair B |
| Flashback {4}{U} | keyword 1 (Scour All Possibilities); field 1 (Silent Departure) | pair B |
| Flashback {5}{B}{B} | field 2 (Sever the Bloodline, Moan of the Unhallowed); keyword 1 (Chainer's Edict) | pair B |
| Flashback {5}{U}{U} | keyword 3 (Multiversal Recruitment, Dematerialize, Fervent Denial); field 1 (Cackling Counterpart) | pair B |
| Flashback {G} | field 2 (Memory's Journey, Ancient Grudge); keyword 1 (Ray of Revelation) | pair B |
| Flashback {W} | keyword 1 (Thrill of the Hunt); field 1 (Purify the Grave) | pair B |
| Put target creature on top of its owner's library. | `(move t :to library)` 5 (Excommunicate, Forced Retreat, …); `… :position top` 1 (Griptide) | pair D |
| Return target creature card from your graveyard to the battlefield. | `t` 6 (Zombify, …); `c` 1 (No One Left Behind) | name only |
| Tap target creature. It doesn't untap during its controller's next untap step. | `(permanents creature)` 2 (Sleep of the Dead, Take into Custody); `creature-permanent` 1 (Ojutai's Breath) | pair A |
| Target creature gets +4/+4 until end of turn. | `(permanents creature)` 5 (Mammoth Growth, …); `creature-permanent` 1 (Titanic Growth) | pair A |
| Target creature gets -2/-2 until end of turn. | `creature-permanent` 2 (Disfigure, Stab); `(permanents creature)` 1 (Gollum's Bite) | pair A |
| Target creature gets -4/-4 until end of turn. | `creature-permanent` 6 (Grasp of Darkness, …); `(permanents creature)` 1 (Whack) | pair A |
| When ~ enters, put a +1/+1 counter on target creature. | `creature-permanent` 14 (Ironpaw Aspirant, …); `(permanents creature)` 1 (SP//dr) | pair A |
| Whenever a creature you control enters, ~ deals 1 damage to each opponent. | `p` 1 (Impact Tremors); `o` 1 (Warleader's Call) | name only |
| Whenever you gain life, target opponent loses that much life. | `t` 2 (Vito, Defiant Bloodlord); `o` 1 (Sanguine Bond) | name only |
| Whenever ~ deals combat damage to a player, create a Treasure token. | the same code; Hoard Robber adds a comment quoting 111.10a | comment only |
| {T}: ~ deals 1 damage to target player or planeswalker. | `p` 2 (Fervent Paincaster, Goblin Fireslinger); `t` 1 (Chandra's Magmutt) | name only |

## The pairs of forms, and the merges proposed (not applied)

Counts: `sh counts.sh` in the session scratchpad, one `ast-grep run --custom-languages allow --lang card -p
PATTERN cards/oracle` per line (matches, files). A pattern ending in `$$$` also counts the shorter form.

**A. `creature-permanent` vs `(permanents creature)`** (6 texts). The prelude selector is
`(defselector creature-permanent () (permanents creature))`: a pure alias, so one makes the other
redundant. As a target set: `creature-permanent` 549 uses, `(permanents creature)` 141 (pattern
`(target $T … $$$O)`); everywhere: 562 and 240. Proposal: one way, chosen by the owner.
Either drop the alias (its comment, "a creature spell is not a creature permanent", is what `permanents`
already says):
`ast-grep run --custom-languages allow --lang card -p 'creature-permanent' -r '(permanents creature)' -U cards`
then delete the `defselector`; or keep it for targets only:
`ast-grep run --custom-languages allow --lang card -p '(target $T (permanents creature) $$$O)' -r '(target $T creature-permanent $$$O)' -U cards/oracle`.
Recommended: drop the alias (one name for one set; no other `*-permanent` selector exists).

**B. `(flashback (cost M))` (a card field) vs `(keyword flashback M)`** (12 texts). The field compiles to
exactly the keyword (`compile/mod.rs`, "the prelude keyword with its mana cost") and refuses any cost but
mana, which the keyword can't take either. 38 files vs 50. Redundant. Proposal: keep the keyword, remove the
field and its doc line:
`ast-grep run --custom-languages allow --lang card -p '(flashback (cost $M))' -r '(keyword flashback $M)' -U cards/oracle`.
(A flashback cost with other parts, a gap today, would then extend the keyword's parameter to a cost.)

**C. `(spells)` vs `(spells any)`** (1 text). `(spells [PRED])`: `any` is the default. 67 vs 19 files.
Redundant. Proposal: `-p '(spells any)' -r '(spells)' -U cards/oracle`.

**D. `(move X :to library)` vs `… :position top`** (1 text). Top is the default (`Place::Top`). 19 files
write `:position top`. Redundant. Proposal:
`-p '(move $$$A :position top $$$B)' -r '(move $$$A $$$B)' -U cards/oracle` (review the diff: the option may
come before others). Or the reverse, requiring the position for a library: the owner's call.

**E. `other` vs `(not (is this))`** (Part 1, text 3). Same set (`Pred::Other`). 488 files use `other`,
70 `(not (is this))`. Redundant. Proposal: `-p '(not (is this))' -r 'other' -U cards/oracle`, then
`tcg ir` before and after: the IR changes from `Not(Is(This))` to `Other` and nothing else. Keep the
`(is this)` form where it isn't negated.

**F. Operand order inside `and`/`or`** (texts 3, 6, 7). Not a pair of forms; no merge. Proposal: let
`template-cards.py`'s `same_meaning` (or step 3) sort operands, so the scan stops listing them.

**G. `(cards-in (players) Z)` vs `(objects Z)`** (text 8), for a zone every player has (graveyard,
library, hand). Same set. `(cards-in (players) Z …)` 37 files, `(objects Z …)` 265 (all zones). Proposal:
`-p '(cards-in (players) $Z $$$P)' -r '(objects $Z $$$P)' -U cards/oracle`, IR checked as for E (the
owner field goes from `Some(Players)` to `None`).

**H. `:hidden` on a choice from a hand** (text 4). 77 files write it on `(choose … (cards-in P hand) …)`,
196 don't. Not redundant with anything: it is a host hint (O1). Proposal: a convention, the owner's to set:
either "a choice from a hidden zone says `:hidden`", applied with
`-p '(choose $N (cards-in $P hand) :by $Q $$$A)'` reviewed by hand (the option must go before `:in-order`),
or the compiler derives the hint from the set's zone and the option is dropped.

**I. `(not (holds X P))` vs `(holds X (not P))`** (text 5). **Not redundant**: they differ when X has left
(the first is true, the second false). 20 and 15 files. No merge; each card has to be read for which it
means. For "unless it escaped" both are right (above); the one Uro writing could be made like Kroxa's for
consistency: `-p '(holds this (not (cast-via escape)))' -r '(not (holds this (cast-via escape)))'`.

**J. Choose, then act on the set vs `together`** (text 1). `(as S (for-each p PLAYERS (choose c … :by p) (yield c)))`
then the verb on S, vs `(together (for-each p PLAYERS (choose c … :by p) VERB c))`. Same meaning when the
verb is an action `together` can join (not `pay`, `exile-linked`, `exile-until`, its doc line). The first
shape has 34 uses, not all followed by one verb. No codemod proposed: the shape spans two forms, so it is
a hand rewrite per card; propose `together` as the convention.

**K. `(move (top-of-library P N) :to graveyard)` vs `(mill P N)`** (found doing step 1's O4, not by the
scan). The prelude's `mill` is exactly that move. 9 cards write the move and say "mill" in their Oracle text
(Belltower Sphinx, Grindclock, Jace Memory Adept, Jace's Erasure, Merfolk Mesmerist, Screeching Silcaw,
Sivriss, Sword of Body and Mind, Vedalken Entrancer). Proposal:
`-p '(move (top-of-library $P $N) :to graveyard)' -r '(mill $P $N)' -U cards/oracle`; the IR is unchanged.

**L. Names and comments** (5 texts). Nothing to merge.

## Scenarios

`cards/scenarios/two-ways.sx`, in the gate (`scenarios::card_scenarios_pass`); written from the Oracle text,
the rulings and the rules: `./target/release/tcg xmage --file cards/scenarios/two-ways.sx` reports 4 pass.

- Goblin Electromancer / Wizards of Thay: Lightning Strike cast from the hand with one Mountain; the
  opponent is at 17.
- Soul Shatter / Flare of Malice, three players: each opponent sacrifices its creature of greatest mana
  value (Hill Giant, Craw Wurm), keeps the other; the caster's creature stays.
