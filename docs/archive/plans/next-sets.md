# Plan: the next sets (K7, after Innistrad) — draft

Status: **closed** (2026-11-19): K7 ended as the MVP; what comes next is `docs/archive/plans/k8-corpus-analysis.md`. Earlier status: in progress (2026-11-18). Decisions taken while you were away, following §3's
recommendation: finish the started blocks first, whole blocks, Dragon's Maze's split cards
later, no release tag without you. Progress: Mirrodin Besieged 147/150, New Phyrexia 159/170
(branch `k7-mbs-nph`; v0.5 "K7 status: Mirrodin Besieged and New Phyrexia").

Done so far: Magic 2012 (234), Scars of Mirrodin (234), Innistrad (254): 722 cards, all
playable. The rule for what comes next is v0.5 §7 and Q5: order the work by **mechanism
coverage** (how many cards in the whole corpus a construct unlocks), with whole sets as the
unit that tests the constructs together.

## 1. What the corpus still needs

Counts are Oracle cards in scope (`legal:commander OR restricted:vintage`, 32,659 cards) whose
text matches the mechanic, from the cached `oracle_cards` bulk file (no new requests). They rank
work; they aren't exact.

**Missing primitives** (the card model or the rules, not compositions):

| Primitive | Cards | Note |
|---|---:|---|
| Hybrid mana `{W/U}`, `{2/W}` (107.4e, 202.2d) | 734 | `ManaCost::parse` rejects it today; paying, colors, mana value, devotion all read it |
| Phyrexian mana `{W/P}` (107.4f) | 68 | **done** (New Phyrexia) |
| Designations: monstrous, monarch, renowned, … (`docs/corpus/effects.md`) | ~190 | a named mark on an object or player with rules attached |
| Extra turns, additional combat phases (500.7, 500.8) | 59 + 46 | turn structure |
| Split cards and fuse (709, 702.102) | set-dependent | the card model: two halves on one card |

**Compositions not written yet** (no kernel work expected, the prelude composes them):

| Mechanic | Cards | Mechanic | Cards |
|---|---:|---|---:|
| equip (written per card so far) | 647 | prowess | 109 |
| scry (composed; one card uses it) | 441 | devotion (needs hybrid to be exact) | 61 |
| cycling | 309 | monstrosity (needs designations) | 41 |
| morph, megamorph, manifest (face down exists) | 246 | bestow | 43 |
| kicker | 232 | heroic | 45 |
| landfall | 204 | exalted | 42 |
| convoke | 115 | raid (turn history exists) | 47 |

The full list with keyword actions is `docs/corpus/effects.md`.

## 2. Candidate sets

Grouped by block, since a block shares mechanics. Sizes are the main sets' card counts.

| Sets | Cards | New mechanics | New primitives |
|---|---:|---|---|
| **Dark Ascension, Avacyn Restored** (finish Innistrad block) | 158 + 244 | undying (29), fateful hour, soulbond (26), miracle (20) | soulbond pairing (a two-object link); miracle (cast on first draw: a trigger + permission) |
| **Mirrodin Besieged, New Phyrexia** (finish Scars block) | 155 + 175 | Phyrexian mana (68), living weapon (20), battle cry (16) | Phyrexian mana in the cost model |
| **Magic 2013** | 249 | exalted (42), mostly reprints of known templates | none expected (an integration test, like M12) |
| **Return to Ravnica, Gatecrash, Dragon's Maze** | 274 + 249 + 156 | hybrid mana (734), populate (26), overload (28), scavenge, unleash, detain, extort, evolve, battalion, cipher, bloodrush; fuse in Dragon's Maze | **hybrid mana**; overload (a cost that rewrites "target" into "each"); split cards (Dragon's Maze) |
| **Theros, Born of the Gods, Journey into Nyx** | 249 + 165 + 165 | devotion (61), bestow (43), heroic (45), monstrosity (41), scry | **designations** (monstrous); bestow (a card that's an Aura or a creature) |
| **Khans of Tarkir block** | 269 + … | morph and manifest (246; face down exists), delve (29), prowess (109), raid, outlast, dash | probably none: the expensive parts exist |

## 3. Recommendation

Order by what each set teaches the engine, cheapest first where the value is equal:

1. **Finish the two blocks we started: Mirrodin Besieged + New Phyrexia, then Dark Ascension +
   Avacyn Restored** (732 cards). Most templates are already in the language, the data comes
   from the same era, and the simulator gets complete blocks for its decks. New primitives:
   Phyrexian mana, soulbond, miracle. Phyrexian mana is the first step of the cost model that
   hybrid needs.
2. **Return to Ravnica block** (679 cards). Hybrid mana is the single largest gap in the corpus
   (734 cards), and the block exercises it everywhere: costs, colors, mana value, paying,
   auto-pay. Doing it after Phyrexian mana means the cost model changes once, in two steps
   that test each other. Split cards come with Dragon's Maze; if they're the only blocker
   there, Dragon's Maze can wait (§5).
3. **Theros block** (579 cards). Designations (monstrous) and bestow, and devotion, which is
   exact only once hybrid symbols count.
4. **Magic 2013** whenever a cheap integration run is wanted (it checks the language on a
   fresh mix of reprints and new cards).

After these, the corpus picture is redone with `scripts/gap-frequency.py` and this plan is
revised; Khans (face down reused at scale) is the natural next candidate.

## 4. How each set is done (what worked for SOM and ISD)

1. **Import:** `scripts/scryfall-import.py SET` (the set's paginated search, cached; rulings
   from the bulk file).
2. **First pass:** parallel agents convert following `.claude/skills/card-conversion`; they
   never change the language and report what blocks each card (`cards/sets/SET-gaps.tsv`).
3. **Constructs:** each gap gets a general construct, checked against the CR with `cargo cr`,
   with a test in `crates/tcg-harness/tests/k7_SET.rs`; rank gaps with
   `scripts/gap-frequency.py`, never per-card code.
4. **Later passes** until the set is complete; `tcg set SET` writes its status page.
5. **Review** the agents' flagged readings against the CR and the rulings (it found three
   engine bugs in Innistrad).
6. **Play it:** two deck presets for the simulator; `node scripts/choice-audit.mjs` (every
   decision has a UI and a readable label); a game in the browser.
7. **Gate:** all tests, clippy, rustfmt, `cargo cr check`, golden native == wasm (CI's steps,
   run locally before each commit).

## 5. Decisions for you

1. **Order.** Finish the started blocks first (recommended), or go straight to hybrid mana
   (Return to Ravnica) for the biggest corpus gain?
2. **Whole blocks or main sets?** Small sets (Dragon's Maze, Born of the Gods) bring a mechanic
   or two each; doing blocks whole keeps the set pages and deck presets coherent.
3. **Split cards.** Build the split-card model with Dragon's Maze, or skip Dragon's Maze until a
   later set needs split cards anyway?
4. **Versioning.** Tag a release per completed block (0.2.0 after the two finished blocks, …)?
