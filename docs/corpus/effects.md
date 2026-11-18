# Effects and keyword actions: primitive, composed, or missing

Rule (user, 2026-11-17): **a kernel verb only for a true outlier, and only if it can't be composed
of simpler verbs.** Everything else is a prelude definition (`cards/prelude.card`) built from the
primitives below. Counts are Oracle cards in scope (`legal:commander OR restricted:vintage`,
32,659 cards) using the effect, from `scripts/oracle-analysis.py` (effects: sentence patterns;
keyword actions: Scryfall's keyword list). Regenerate the counts when the bulk data changes.

## Kernel primitives (IR verbs and statements)

The minimal set the prelude composes from. Each changes state in a way nothing else can.

| Primitive | Uses (effect pattern) | Notes |
|---|---:|---|
| move (zone change, top/bottom, under a controller) | exile 2453, put into a zone 1577, return to hand 1559, onto the battlefield 1050 + 955 | every zone change is one verb with a cause |
| draw | 3590 | |
| create-tokens | 3507 | token definitions are data |
| damage | 3134 | results by event (120.3) |
| put-counters / remove-counters / double-counters / add-counter-of-each-kind | 2928, 216, (double 329) | objects and players |
| add-mana | 2200 | |
| choose / choose-number / choose-player / choose-value (with `:in-order`) | 2146 | decisions are statements |
| gain-life / lose-life | 1776, 1106 | |
| destroy | 1759 | 701.8, regeneration replaceable |
| sacrifice, discard | 1451, 1268 | |
| reveal, look-at, shuffle | 1249, 632, 1208 | |
| pay (optional or not) | 1187 | costs as statements |
| tap / untap | 706, 748 | |
| counter (a spell/ability) | 497 | |
| copy-spell | 235 | |
| attach / unattach | 235 | legality checked (701.3b) |
| effect (rules with a duration: pt change 4733, grant ability 3940, gain control 355, lose abilities 134, prevention 491, …) | | continuous effects are data (`Mod`s per layer), not verbs |
| phase-out, flip-coin, end-turn, skip-next-combat, play-free, control-next-turn | 58, 163, … | |

## Composed in the prelude (no kernel code)

| Keyword action | Cards | Definition |
|---|---:|---|
| exile | — | move with cause exile |
| search | 995 | hidden choose from a library |
| mill (701.17) | 589 | move top N to the graveyard |
| scry (701.22) | 425 | look, choose (in order) to the bottom, order the rest |
| regenerate (701.19) | 411 | a one-shot replacement effect |
| surveil (701.25) | 275 | look, choose to the graveyard, order the rest |
| fight (701.14) | 145 | two simultaneous damage events, if both are still creatures |
| investigate (701.16) | 141 | create a Clue token (its ability is data) |
| proliferate (701.34) | 96 | choose, may, add-counter-of-each-kind |
| set-life, each-player, unless-pays | | |

## Composable now, not written yet

| Keyword action | Cards | Composition |
|---|---:|---|
| amass (701.47) | 71 | put counters on your Army, or create a 0/0 Army token first |
| explore (701.44) | 55 | reveal the top card; land → hand, else a +1/+1 counter and may put it into the graveyard |
| connive (701.50) | 50 | draw, discard; a +1/+1 counter if the discard was nonland |
| incubate (701.53) | 33 | create an Incubator token with N +1/+1 counters (its transform needs DFC) |
| adapt (701.46) | 25 | if no +1/+1 counters, put N |
| bolster (701.39) | 24 | choose the creature with the least toughness among yours, put N |
| collect evidence | 22 | an exile-from-graveyard cost with a total mana value |
| suspect | 19 | a designation (see below) |
| goad (701.15) | 85 | requirement effects with a duration (attack, not the goader) |
| exert | 36 | "doesn't untap during your next untap step" (exists) + a flag |

## Missing primitives (each is general: many cards wait for it)

Updated 2026-11-18: most of this table was built during Scars of Mirrodin and Innistrad (v0.5
"K7 status"); what's left, and what the next sets need, is in `docs/plans/next-sets.md`.

| Missing primitive | Cards waiting | Why it can't be composed |
|---|---:|---|
| hybrid mana (107.4e) | 734 | the cost model: a symbol payable two ways (colors, mana value, devotion read it) |
| Phyrexian mana (107.4f) | 68 | the cost model: a symbol payable with mana or 2 life |
| designations (monarch, initiative, monstrous, renowned, suspected) | 89 + monstrosity 37 + suspect 19 | a named, permanent mark on a player or object with rules attached |
| extra turns and extra combats | 56, 46 | turn structure |

Built since this table was first written: double-faced cards and transform, face-down objects,
reveal-until, tokens that copy objects, emblems, restricted mana, cost reduction, turn history,
defending player.

## Out of scope or true outliers (no kernel verb unless a set needs it)

| | Cards | Note |
|---|---:|---|
| venture into the dungeon, the Ring tempts you | ~32, ~39 | a game-wide extra object with its own rules: a primitive per subsystem if ever needed |
| Attractions (open an attraction, roll to visit) | 21 | a separate deck |
| learn (outside the game) | 21 | needs a sideboard |
| meld | 7 | card model, after DFCs |
