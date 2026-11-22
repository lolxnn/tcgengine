# Unattended run, 2026-11-20 to 21: gap rounds and random census slices

The owner left the machine running with a plan: build the largest open gaps, measure with random
census slices, fix what the reviews find; commit only on a green gate, push once at the end, stay
under about 8M tokens. This is what happened. Seven commits, `821f2d0` to `3e35717`, all with
`scripts/check.sh commit` exiting 0.

## The numbers

| | Before | After |
|---|---:|---:|
| Cards playable | 1,600 (4.9%) | 1,702 (5.2%) |
| Missing pieces built | 43 | 55 |
| Tests | 358 | 377 |
| Bench (decisions/s vs baseline) | 105% | 105% |

**How much of the untried corpus converts today:** three random slices of 60 cards each, drawn
from the 26,000 cards nobody had tried: 51, 44 and 49 accepted, **144 of 180 (80%)**. Most of the
remaining corpus needs nothing new; the rest falls on registered gaps, few of which block more
than a handful of the sampled cards each.

## Gaps built (14), each with a test

| Gap | Corpus cards | Construct |
|---|---:|---|
| Until the end of your next turn | 97 | `(effect :until-end-of-your-next-turn …)` |
| Stun counters | 99 | a game-rule replacement (122.1d) |
| N mana of any one color | 89 | `(add-mana you (one-of …) :times N)` |
| Cycling triggers | 87 | `(cycles x PRED)`; "cycle or discard" is a discard trigger |
| The Nth event each turn | 172 | trigger option `:nth N` |
| Keyword counters | 113 | layer 6 (122.1b); decayed still refused |
| Rolling a die | 87 | `(as r (roll-die you 20))` |
| Card types among a set | 85 | `(card-types-among SET)` (delirium) |
| Colors among a set | 16 | `(colors-among SET)` |
| When you cast this spell | 89 | `(triggered (casts s (is this)) :zone stack …)` |
| Cascade | 37 | a prelude keyword on it |
| Turned face up | 119 | `(turned-face-up x PRED)` |
| Token copies with exceptions | 212 | `(create-token-copy X :except (MOD …))` |
| (party size, cost reductions, mode counts: built before the run) | | |

Cards blocked on these in earlier censuses were converted: Jeweled Lotus, Command Chair, Jo
Grant, Vial Smasher the Fierce, Elmar, Rom and Leeta, Owen Grady, Loathsome Troll, Beastie
Beatdown, and others.

## Kernel defects found and fixed (each with a regression test)

1. **Tokens never triggered "enters" abilities.** Token creation isn't a Move event, and "enters"
   patterns matched only moves: "whenever a creature enters" ignored tokens, and a token's own
   "when this enters" never triggered. About 290 pooled cards have an enters trigger. The most
   serious defect of the run; found while testing token copies.
2. **Mana of a chosen color dropped its spending restriction**, and castability read a restriction
   against the card in hand rather than the spell it would become (Jeweled Lotus).
3. **A mana ability that costs mana was offered with nothing to pay it** (Mossfire Valley),
   leaving a payment whose only way out was Cancel; also, earlier in the run, one offered while
   its own {T} was still owed.
4. **"Can't cast" didn't apply to casts during resolution** (free casts, cascade).
5. **A discard moved elsewhere by a replacement wasn't a discard** (madness-style exile).

Plus, before the run but in the same session: the hung random games (three causes, now failing
fast past `MAX_DECISIONS` instead of hanging), and the layer engine's cubic slowdown with many
"until end of turn" effects.

## Compiler guards against silent traps

- Stun and keyword counters are no longer refused (implemented); decayed counters still are.
- A player's protection from a quality is refused (it compiled and did nothing).
- `:zone stack` on triggered abilities is now accepted (listened for).

## Scope decisions

- **Dungeons quarantined** (the owner's call before the run): `quarantine/dungeons`, 68 cards.
- **Sticker-referring cards quarantined:** `quarantine/stickers`, 14 cards, following the
  documented decision on sticker and attraction cards themselves (`docs/corpus/problematic-cards.md`).
  Worth a glance: it extends an existing decision rather than making a new one.

## The review, and what it cost

Each slice: every file checked, every agent doubt read or tested, a blind second conversion on a
15-card sample in isolated copies. Across the three slices the second run matched 37 of 45; in
the differences the first conversion was right or equivalent in all but one (Combustion
Technique, adopted). The doubts found every kernel defect above.

Tokens, roughly: three slices of about 360k each for conversion plus 70–80k for the sampled
second runs (about 1.3M), and the gap building, testing and reviews (about 4.5M); about 6M of the
8M budget.

## Mistakes on my side, recorded

- Twice a background gate's notification showed exit 0 while the gate had failed (the wrapper
  ended with `echo`). The first time I committed a failing state locally and amended it before
  anything was pushed; the background runs now propagate the gate's exit code, and the
  gate-exit-code memory says so.
- Before the run, I waited out several 10-minute timeouts on a hung test. Random games now fail
  at once naming the seed, and diagnostics run under 20–90 second limits.

## What's next

The largest open gaps after this run, by corpus cards: modified permanents (44), cost reductions
that depend on targets (43), attacked-or-blocked this combat (24), "that many" in batch triggers
(came up three times in r3), copying abilities, aura enters attached, vote. A further random slice
would tell whether the 80% holds.

## Continuation (same day, after the first push)

Four more gap rounds, each with a test, and two targeted census slices: playable cards 1,702 → 1,749 (5.4%), tests 377 → 383. Commits `c3693eb`,
`6df5aee`, `202a424`.

| Gap built | Corpus cards | Construct |
|---|---:|---|
| Modified permanents (700.9) | 44 | the predicate `modified` |
| "Three or more", "that many" in batch triggers | 23 | `(one-or-more PATTERN :count n)` |
| Token copies tapped and attacking | 28 | `(create-token-copy X :tapped :attacking)` |
| "Except it isn't legendary" | 41 | `(remove-supertypes legendary)` |

**Targeted slices** (cards matching a just-built gap): m1, 31 of 43 cards mentioning modified;
t1, 12 of 27 token-copy cards (most of the rest wait on keywords: dash, myriad, backup, exert,
saddle). Plus The Ur-Dragon, The Ur-Sphinx, Everett K. Ross and Romana II, blocked only on the
gaps built. Second runs: m1 10 of 15 identical, 4 equivalent, 1 adopted; t1 10 of 10 identical.

**Defects found and fixed:**

6. **`:attacking` wasn't a flag** in the compiler: an option after it was swallowed as its value,
   so `:tapped :attacking :except (…)` dropped the exceptions silently. No pooled card was hit;
   a compiler test now guards it.
7. **The Scryfall importer dropped color indicators.** Back-face colors were guessed by the
   converters; the raw format now carries them (35 files backfilled). The audit found
   **Rograkh, Son of Rohgahh** colorless instead of red.

**Process note:** a conversion agent that had finished its batch kept waiting on background
work of its own; it was stopped once noticed (nothing lost: its batch was already reviewed).
Briefs now tell agents to leave nothing running.

**Bench:** 98–102% of the baseline in the last gates (105% earlier); within the gate's
tolerance, but worth watching.

## Second continuation (after the owner's go-ahead)

Commits `6762f32` and `955bf5e`; playable cards 1,749 → 1,778 (5.5%), tests 383 → 388.

| Gap built | Corpus cards | Construct |
|---|---:|---|
| An existing card onto the battlefield attacking | 57 | `(move c :to battlefield :tapped :attacking)` |
| Devotion | 61 | `(devotion you red)`, `(devotion you black green)` |
| Different names | 56 | `(names-among SET)` |
| Changeling | 62 | `(keyword changeling)`, with all 367 creature types of 205.3m |

**Targeted slice g2:** a seeded 45 of the 235 untried cards using them: 29 accepted. Ninjutsu
blocked 7 of the other 16: the obvious next gap (36 corpus cards).

**Defect 8, found by the sampled second run:** a continuous effect from a resolving spell or
ability re-read its numbers on every layer pass, so "+X/+X where X is your devotion" kept
following devotion. Numbers are now fixed as the effect is created (611.2c); 8 pooled cards were
affected, all fixed at once, with a test.

## Third continuation ("implement a bunch more")

Commits `5b75ad2` to the one carrying this section; playable cards 1,778 → 1,842 (5.7%), tests
388 → 404, cards blocked by a known missing piece 4,401 → 3,893.

| Built | Corpus cards | Construct |
|---|---:|---|
| Ninjutsu | 36 | `(keyword ninjutsu {1}{U})`: a return-to-hand cost, `unblocked`, `:attacks` |
| Attacking a given player | 43 | `:attacks P` on move, create-tokens, create-token-copy |
| Unearth, explore, amass | 56, 55, 71 | prelude |
| Goad | 83 | `(goad t)`: must attack, a player other than the goader if able |
| Extra turns | 54 | `(extra-turn you)` |
| The next turn's upkeep | 57 | `(delayed … :next-turn …)` |
| Cumulative upkeep (mana costs) | 65 of 85 | `(mana-times COST N)` |
| Madness, exile-zone triggers | 61 | `(cast-paying X COST)`, `:zone exile` |
| Kindred | 73 | the capability gate lifted |
| Enters transformed | 67 | `(move … :transformed)` |
| Moving counters | 54 | `(move-counters FROM TO [N] [:kind K])` |
| All / no creature types | 17 | `(all-creature-types)`, `(no-creature-types)` |

**Cards converted:** 26 that earlier censuses had blocked on gaps now built, and slice g3 (a
seeded 60 of the 616 untried cards using the new keywords): 38 accepted; second run 11 identical,
4 equivalent.

**Defects found and fixed:**

9. **Macro hygiene renamed words**: a binding name that was also a subtype word in the same
   prelude macro became `army%1` everywhere. The compiler now refuses such a card (none in the
   pool had one).
10. **"Creature types" were the subtypes found on creature cards**, so an artifact creature's
    Equipment counted as one. Now the rules' list (205.3m).

**Bench:** the exile-zone listeners cost about 3% (every exiled card was scanned on each
event batch); the database now marks the few cards whose triggers work in exile. Measured alone:
about 99% of the baseline (it was 105% earlier in the run; part of the rest is noise while
agents share the machine).
