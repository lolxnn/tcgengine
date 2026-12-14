# Effects and keyword actions: primitive or composed

Rule (owner, 2026-11-17): **a kernel verb only for a true outlier, and only if it can't be
composed of simpler verbs.** Everything else is a prelude definition (`cards/prelude.card`) built
from the kernel's primitives. Read this before proposing a new verb.

This file states the rule and the families. It doesn't list the vocabulary, which changes every
week; the sources below do. (Until 2026-11-22 it carried tables of "missing" and "not written
yet" actions with card counts; they had gone stale, and `cards/gaps.tsv` is the list of what's
missing.)

## What exists today: where to look

| To know | Run or read |
|---|---|
| Every form the compiler accepts, by family, and how many cards use each | `python3 -I scripts/constructs.py`, then `target/corpus/constructs.md` and `constructs.tsv` |
| The cards that use a form (for an example to copy) | `python3 -I scripts/constructs.py --find NAME`, or `rg -l '\(NAME ' cards/oracle` |
| What is composed in the prelude (`defverb`, `defkeyword`, `defselector`) | `rg -n '^\(def' cards/prelude.card` |
| The kernel's verbs | `enum Verb` in `crates/tcg-ir/src/prog/verbs.rs` |
| Whether a form is compiled, and with which options | `rg -n '"NAME"' crates/tcg-lang/src/compile/` |
| What is missing, and how many cards wait for it | `cards/gaps.tsv` (`scripts/gaps.py list`) |

## Kernel primitives: the families

The minimal set the prelude composes from. Each changes state in a way nothing else can.

| Family | What it covers |
|---|---|
| move | Every zone change is one verb with a cause: exile, return to hand, put onto the battlefield, top or bottom of a library, under a controller, tapped, attacking, transformed, attached, with counters. |
| draw, discard, sacrifice, destroy | Each is its own event because rules and replacements name it (701.8 destroy and regeneration; 701.9 discard; 701.21 sacrifice). |
| damage | Results follow by event (120.3): life loss, counters, marked damage, excess damage. |
| counters | Put, remove, move, double, one of each kind; on objects and players. |
| tokens and copies | Token definitions are data; a token can copy an object, with exceptions. |
| mana | Adding mana, with its source and spending restriction recorded. |
| life | Gain, lose, set. |
| decisions | choose, choose-number, choose-player, choose-value, may: decisions are statements. |
| information | reveal, look-at, shuffle. |
| pay | A cost paid during resolution, optional or not. |
| tap, untap, attach, unattach, phase-out, transform, turn face up or down | State changes of a permanent. |
| spells on the stack | counter, copy-spell, retarget, cast or play a card (free or paying). |
| effect | A rule with a duration: power and toughness, abilities, control, prevention, restrictions. Continuous effects are data (`Mod`s per layer), not verbs. |
| delayed and reflexive triggers | "At the beginning of the next end step", "when you do". |
| turn structure and designations | Extra turns, ending the turn, skipping steps; the monarch, saddled, plotted, prepared, paired. |

## Composed in the prelude (no kernel code)

Keyword actions are prelude verbs over those primitives: search, mill, scry, surveil, regenerate,
fight, investigate, proliferate, explore, amass, goad, bolster, and others. Most keywords are
prelude definitions too: flying's block restriction, persist, undying, evoke, escape, buyback,
plot, dash, bargain, offspring, storm, soulbond, rebound. Ten keywords are read by kernel
procedures and declared intrinsic in `crates/tcg-lang/src/compile/mod.rs` (first strike, double
strike, trample, deathtouch, lifelink, haste, infect, wither, vigilance, flash). A few prelude
keywords have an empty definition because the casting rules read them from the card (convoke and
delve in the payment, kicker, morph).

The test for intrinsic: a keyword is intrinsic only if a rule outside its own 702 entry names it
(v0.5 §5.9).

## Out of scope

Dungeons, the initiative, stickers and attractions, and a few single cards are quarantined:
`docs/corpus/problematic-cards.md`.
