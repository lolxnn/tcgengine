# Session report: 2026-11-23 (evening): work ordering adopted, classification, echo, connive, energy

From commit `958acad` to `bba61f1`, plus this report. Every commit went through the gate (exit
code read) and was pushed.

## Decisions (owner)

- **Work ordering**: the opinion `docs/archive/opinions/2026-11-23-work-ordering.md` was adopted,
  with three amendments. Pieces are ranked by the cards they unblock, weighed against what they
  cost to build. The classification pass is timeboxed. Every session has a calibration slot for
  one kernel silent error. "How work is ordered" in `docs/ROADMAP.md` was rewritten.
- **"Last turn" on turn 1** is false: `last-turn` yields none with no previous turn, and a
  comparison with it is false. Sage of Ancient Lore's XMage test now passes.
- **Seek and conjure** (digital-only) are quarantined.
- **Damage from several sources at once**: "is dealt damage" triggers once, for the total.
  - Built in `match_triggers`: a damage pattern that doesn't bind its source merges a batch's
    damage to one recipient.
  - A pattern with `:source (s …)` stays per source.
  - Phyrexian Negator's XMage test now passes.

## Classification

- `gaps.py card_gaps` classifies a card by its known gaps: its certain gaps, the rows a
  conversion named it in, and the clean pattern rows its text matches.
  - A pattern that matches a card we play is loose. It classifies nothing until repaired:
    18 rows (`gaps.py loose`).
- `sole` now means "the only known gap" for every open row; `gaps.py rank` sorts by it.
- `gaps.py sync` could run again after two fixes:
  - It took a keyword as supported when a played card carried it written out longhand (fading,
    backup, adapt). Built layout and cost rows weren't modelled (room, prepare, prototype, {C}).
  - It deleted curated rows of a certain kind (`cost/discard-hand`, `keyword/kicker-two-costs`).
- Blocked went from 3,502 to 5,041 and unattempted from 25,515 to 23,976. Keywords supported
  fell from 85 to 80 (the longhand ones).
- The opinion had overstated the work: no large prose row lacked a pattern. What is left is
  repairing the 18 loose ones.

## Pieces built, with their cards

| Piece | Form | Cards |
|---|---|---|
| Echo, 702.30a | prelude keyword; kernel predicate `came-under-control-since-last-upkeep` (event log, not turn numbers: control returned as a turn begins precedes its upkeep) | 49 of 50 (Shah of Naar Isle: `prose/echo-cost-paid-trigger`) |
| Connive, 701.50 | prelude verb `(connive O N)` | 37 of 50 (13 blocked; 3 on `prose/connives-trigger`, 701.50f) |
| Energy, 107.14 | cost part `(pay-energy N)`, event `RemovePlayerCounters`; X announced for an activation paying X {E} or X life | 120 of 142 cards with {E} (5 on `prose/player-counters-event-pattern`) |

Batch agents converted the cards (four agents). Their doubts were read, and three led to
changes:
- **X never announced** (energy batch A): `(pay-energy x)` in an activation cost compiled, but
  X stayed 0. The kernel now announces X.
- **Consulate Surveillance** used the "source of your choice = permanents or spells"
  approximation. It is blocked on `prose/choose-damage-source`.
- **The Motherlode** was blocked on a supposed 611.2c defect (an `effect` fixing the set of a
  rules-changing effect). Correction (next session): there is no such defect. The kernel
  re-evaluates the set of an effect whose mods are all rules (`chars.rs`, 611.2c), and the
  harness test `rule_effect_applies_to_later_objects` confirms it. The card is converted, and
  the gap row was removed.

## Calibration

- **Damage loops**: 15 cards dealt damage in a `for-each` without `together`, one event at a time
  (Rakdos Charm, Blasphemous Act, Slagstorm, Chandra the Firebrand, …). They are now one
  simultaneous event (608.2e). Aggravate is left as is: it binds the damage each creature was
  dealt.

## Numbers

| Indicator | Start | End |
|---|---|---|
| Cards playable | 3,394 (10.4%) | 3,599 (11.1%) |
| Cards blocked by a known missing piece | 3,502 | 4,848 |
| Cards not attempted yet | 25,515 | 23,964 |
| Missing pieces | 527 open, 112 built | 531 open, 115 built |
| Harness tests | 493 | 502 |
| XMage tests | 1,070 pass | 1,076 pass |

## Next

- The 611.2c defect (`prose/rules-effect-on-later-objects`) is the next calibration slot.
- The next pieces by `gaps.py rank`: suspend, station, the Ring tempts you, foretell. Also
  `prose/player-counters-event-pattern`, which blocks 5 energy cards.
- Repair the 18 loose patterns.
- Runner: `assertCounterCount` on players and `runCode` would make several energy tests run.
  No converted energy card had an XMage test that ran.
