# Master plan: the final leg

Adopted 2026-12-01 by the owner (Davide). This is the plan of record for converting the rest of the card
corpus. `docs/ROADMAP.md` holds the project's state and the open items outside this plan; it points here
for what is being worked on. Update the **Status** table below whenever a step starts, stops or ends.

Origin: Fable's plan (written from `docs/archive/reports/2026-12-01-implementation-facts.md`), the working session's
reply (`docs/archive/opinions/2026-12-01-final-leg-plan-reply.md`) and Fable's approval with two
amendments. This file merges all three; where they differ, this file wins.

## Status

| Step | State | Notes |
|---|---|---|
| Phase 0, step 1: compiler refuses unguaranteed meanings | done 2026-12-01 | 1a, 1b, 1c built 2026-12-01. 1d audited 2026-12-01: `docs/reports/2026-12-01-step-1d-audit.md` (52 gaps; 2 hit cards, 1 crash). Fixed 2026-12-01: the 2 card gaps (`modified`, protection from everything vs Auras) and the crash. **Policy (the owner, 2026-12-01):** make the small clear ones work, refuse the rest at compile or load time with the rule; verify each agent claim as it is handled. 1d done 2026-12-01: O1–O4 decided by the owner and applied (`:hidden` a host hint; `delayed` states its lifetime, `:forever` added; `targets` as is; `move :cause mill` removed); the five items left are deferred in `docs/ROADMAP.md` ("Left by step 1d") |
| Phase 0, step 2: one text said two ways | done 2026-12-01 | `docs/reports/2026-12-01-step-2-two-ways.md`. Scan: 14 texts with different IR, 25 with the same. Of the 14, none has a wrong version: 8 mean the same (scenarios `cards/scenarios/two-ways.sx` check the 2 that rest on the engine), 6 are scan false positives (code carrying the card's own overload text, blitz cost or toughness). 0 cards fixed, 0 left undecided. 12 pairs of forms behind the 33 same-meaning texts; 9 merges proposed with codemods, **waiting for the owner** |
| Checkpoint A | approved 2026-12-02 | the owner's go ("pre-approved", 2026-12-02): phase 2 may start; not started yet |
| Phase 1, step 3: mechanical equivalence | done 2026-12-01 | `docs/reports/2026-12-01-step-3-order-free.md`: the owner approved the order-free list 2026-12-01; built `tcg_ir::normal` (`tcg ir --normal`, `scripts/census-blind.py --compare`). Blind pairs recompared: 1,164 pairs, 1,157 compile, equal 687 as compiled → 705 in normal form; 452 differ in form (16 by `let` inlining, 15 by unread fields: not approved), for step 5. The 719 old blind files committed in `cards/census/blind-2026-11/` |
| Phase 1, step 4: per-card verification record | done 2026-12-02 | `docs/reports/2026-12-02-step-4-record-proposal.md` (the owner approved all 13 decisions 2026-12-02). Built: `derive(Canon)` (`crates/tcg-derive`), every IR type on it, the card database's hash fixed (it hashed abilities as `Debug` text); `tcg_ir::stable` card hash, `Prelude::version` corpus version (layout and `tcg fmt` change neither: `verify_hashes` tests); `cards/verify/` and `tcg verify hash/record/gate/scenarios/xmage/stale`, `census-blind.py --compare --record`; `tcg verify gate --check` in the commit gate (about 1 s). Backfill (`scripts/verify-backfill.py`): gate 9,341, blind compared 1,356 (equal 850, differs 499, blind-refused 7) and judged 131, scenario 2,516 (1,449 cards), xmage 2,897 (1,138 cards), audit 165 |
| Phase 1, step 5: baseline audit | done 2026-12-02 | `docs/reports/2026-12-02-step-5-baseline.md`. 100 cards (seed 20261202, of 6,869 unchecked; `scripts/sample-unchecked.py`), blind conversion (3 contaminated) and 196 scenarios (`cards/scenarios/step5-baseline-*.sx`). 6 pairs differed: 3 equivalent, 2 blind wrong, **1 card wrong** (Spreading Flames, `choice`, 115.6; fixed). **Baseline 1% [0.2%, 5.4%] (Wilson 95%); stop rule: more than 3 wrong per 100-card batch.** Same mistake found by shape in 5 more cards. **Follow-ups done 2026-12-02** (commit 6e86fd11 and the next): the 5 fixed (Fiery Justice, Fireball, Fury, Kuldotha Flamefiend, Mythos of Vadrok: 115.6); a check per class: lint `any-number-min`, lint `create-apart` (corpus: Satya only, right), compile-time refusal of a hidden up-to search of a library with no predicate (701.23d), which found 2 more wrong cards (Grinning Totem, Praetor's Grasp: fixed with the new prelude verb `search-any-of`); Mardu Siegebreaker and Adeline judged right; scenarios `cards/scenarios/step5-followup.sx`, rows in `cards/verify/` (batch `step5-followup`). Blind conversion can't leak: `scripts/blind-workspace.py` (a worktree without the sample) and `scripts/sample-unchecked.py SEED 15% OUT --batch-cards FILE` (phase 2's blind draw) |
| Phase 1, step 6: runtime invariants | done 2026-12-02 | `docs/reports/2026-12-02-step-6-invariants.md` (spec and the owner's decisions: `…-step-6-invariants-proposal.md`). Runtime switch `Game::set_checked`; invariants 1–4, 2b, 2c, further 1–6; on in the random games, every scenario, `tcg xmage`, `tcg run --checked`; `check.sh deep`. 2 kernel bugs fixed with tests (a turn-history follow across batches, 400.7/122.6: `SameBatch` now enforced; an SBA loop on a forbidden destruction, 704.3: `Frame::Sba` stops when a pass performed nothing), 2 false positives of the checks corrected; 150 seeds clean; gate +0.8 s. Built in two runs: a first agent (stopped at ≈300k tokens, nothing committed, its work left in the tree on top of b511a152), then a continuation from that tree (≈160k tokens, estimated) |
| Phase 1, steps 7–8 | done 2026-12-02 (7, 8b; 8a); **phase 1 complete** | 8a: `docs/reports/2026-12-02-step-8a.md` (spec and the owner's decisions: `…-step-8a-scenario-choices-proposal.md`). Scenario dialect (an unscripted optional object choice stops; cards put on top keep their order; XMage's unchanged), a decision log, `(choice P (player C))`, `(planeswalker "X")`, bare numbers, several values, `done`; `asked`, `asked-order`, `player-counters`, `won`/`lost`/`draw`, `library` by name, `library-at`, `cant-attack` a defender; `Game::library`. The 37 flipped scenarios scripted (none exposed a wrong card), 10 "isn't offered" scenarios and 15 in `runner-forms.sx` added (2,995, all pass); XMage ratchet unchanged (1,439); unused answers reported, not failing: 149 in 129 scenarios, 200 in 139 XMage tests, for a later triage. 7: `docs/reports/2026-12-02-step-7-gap-classes.md`: all 597 open rows of `cards/gaps.tsv` classed (rows / sum of `sole`): prelude 70 / 837, ir-form 364 / 1,329, kernel 151 / 871, card-model 12 / 148; the 10 cheapest by cards unlocked are listed there for phase 2; 7 rows flagged to re-check as possibly stale. 8b: `docs/reports/2026-12-02-step-8b-form-counts.md` (423 compiled forms + 139 prelude definitions = 562; the paper's counts were IR enum variants) |
| Phase 2: the final leg | in progress: batches 1–6 done 2026-12-03, Checkpoint B passed; top 5,000 attempted (83.8% playable); gap round 2 next | Checkpoint B after 5 batches. Batch 1 (`docs/reports/2026-12-02-batch-1.md`): 100 cards by play rank (`edhrec_rank` 1,743–3,080, `cards/sets/edhrec-batch-1.tsv`, `scripts/next-batch.py`); 78 written, 22 blocked (8 new gap rows), 0 refused; blind 15 (13 comparable: 11 equal, 2 equivalent), 154 scenarios all pass; **0 wrong (stop rule: more than 3)**; ≈13.7k tokens per card written, checks included. Its blind check runs in `scripts/blind-workspace.py`'s worktree (now with the sample's raw and rulings files and the card grammar). **Decided 2026-12-02 (the owner):** top 5,000 by play rank is a first milestone, then 7,500, 10,000, …; gaps weighted by cards they alone block within the cutoff (prelude, ir-form first), gap rounds interleaved. **Lean pipeline built 2026-12-02** (`scripts/batch-packets.py`, `scripts/batch-check.py`, skill section 14): batch 2 trials it (Sonnet converters, Opus blind and judge) against batch 1 on tokens and tool calls per card, wall time, blind error rate. Sample of 10 (ranks 3,082–3,097): TODO lines per card 1: 3, 2: 5, 3: 2, none fully drafted; packet median 5.7 kB, max 10 kB (≈1.5k tokens per card). **Batch 2, the lean trial**
(`docs/reports/2026-12-02-batch-2.md`): ranks 3,082–3,288; 90 written (82 Sonnet, 8 by the Opus hard pass
over 17 set aside), 10 blocked (3 new gap rows); blind 15: 12 equal, 2 equivalent, 1 blind version wrong;
177 scenarios all pass after fixing **1 wrong card** (Athreos, form-meaning) and **2 kernel bugs** (a Saga
back face sacrificed with its last chapter on the stack, 704.5s; "can't pay life or sacrifice for costs"
applied to payments while resolving, 118.12); ≈12.9k tokens per card written (batch 1
≈13.7k), ≈2 tool calls per card converted; **lean pipeline kept**. Open from it: the bare-move-to-battlefield
default (owner, where 110.2a says the effect's player): **done 2026-12-02**
(`docs/reports/2026-12-02-bare-move-110-2a.md`): a bare move onto the battlefield compiles to `:under you`;
`:under owner` (the owner's choice) is each object's own owner; 75 cards and persist/undying name the
controller; XMage unchanged at 1,448; and the `(objects ZONE (is NAME))` audit. **Gap round 1 done
2026-12-03** (prelude rows): `populate`/`populate-as` (701.36), `mobilize` (702.181), `hideaway`
(702.75), `airbend` (701.65) in `cards/prelude.card`; one kernel fix (406.3a: a face-down exiled land
is played, not cast); 30 cards written (`cards/scenarios/gap-round-1.sx`, 41 scenarios), 2 blocked by
other rows; playable 9,856 → 9,886. **Batches 3–4 done 2026-12-03** (`docs/reports/2026-12-03-batches-3-4.md`):
batch 4 is the first on the policy decided 2026-12-03 (300–500 cards, 8 Sonnet converters, blind 15%, Opus
review of every set-aside or doubted card, scenarios on those plus 20% of the rest); 86 + 355 written, 14 +
45 blocked, 2 + 14 wrong found and fixed or blocked; independent scenarios for gap round 1's cards (63
pass). Batch 4's blind sample (3 wrong in 60) tripped the stop rule; causes fixed (`batch-check.py`
ignored printed-field mismatches; lessons added to the brief); **owner, 2026-12-03: resume at 400, stop if
batch 5 trips it again**. Added: `villainous-choice` in the prelude (several `&` statement lists in a
definition); the hook lets `rg -n '"NAME"' crates/tcg-lang/src/compile/` through. **Batch 5 done 2026-12-03**
(`docs/reports/2026-12-03-batch-5.md`): ranks 4,151–4,763; 342 written, 58 blocked; blind 1 wrong in 60 (1.7%):
the stop rule holds; 3 wrong found and fixed or blocked; engine fix 704.5b in its own commit (`5c3b5a5e`).
**Checkpoint B (owner, 2026-12-03)**: `:when COND` on event patterns and madness with any cost (`bcea792a`);
batch 6 to finish the top 5,000, then gap round 2. **Batch 6 done 2026-12-03**
(`docs/reports/2026-12-03-batch-6.md`): ranks 4,765–4,999; 132 written, 8 blocked; 8 wrong found and fixed
before commit (over the stop rule by the batch measure): conversion pauses for gap round 2, as decided. **The
top 5,000 is 83.8% playable** (4,179 of 4,989; `rank_status` over `scripts/corpus.py` and `cards/gaps.tsv`).
**Gap round 2 (owner, 2026-12-04)**: gaps grouped by shared primitive, top 5,000 first, each primitive designed
against the whole corpus; convention-following forms decided by the agent, real choices to the owner on one sheet
per round. R1: 28 prelude keywords (`2f655730`); R2: expressions over recorded state (`84152224`). **Batch 7 done
2026-12-04** (`docs/reports/2026-12-04-batch-7.md`): the 432 cards R1 and R2 unlocked; 398 written, 34 blocked
(17 new rows); 15 wrong found and fixed or blocked before commit (over the stop rule again: conversion batches
pause for the owner's call); engine fix for casualty's cost (`af2826e4`). **The top 5,000 is 85.8% playable**
(4,279 of 4,989, same measure). R3 (clusters D, H, K): `:distinct`/`:same`/`:different-names` on choices and
targets, `cant-cast … :more-than N`, 205.4e in the kernel, batch triggers binding `:objects`/`:players`, zone
sets on `:from`/`:to`, `:except-first-in-draw-step`; 99 cards, 10 rows retired; deferred items for the owner's
sheet. **The top 5,000 is 86.6% playable** (4,319 of 4,989). **Owner, 2026-12-04** (the agent's
recommendations, accepted): conversion batches resume with the pipeline as is (Opus review of every doubted card,
blind check, judge, scenarios); a tripped stop rule means pause and report, not stop; relation constraints
(`:distinct`/`:same`) follow the rulings (both targets illegal), `:one-each` keeps the earlier decision; R3's
deferred forms: `them` for the affected player in `cant-cast`, `:share EXPR` for "share a creature type",
`:distinct` on this-turn counts, `:distinct-targets` on modes; goaded is plain state; base power after 7b is a
stored field. R4 (cluster G): every keyword and special action raises an event matched by `performs`/`acts`
(`:action` play, transform, attach, fully-unlock, counter, commit-crime, roll-die, win-flip/lose-flip,
become-monarch, mill, explore, fight, exploit; `:by`, `:actor`, `:with`, `:amount`, `:from`), `counters-put
:each-counter`, `tokens-created :token`, `becomes-target :player`; 109 cards, 18 rows retired; deferred for the
owner: library-searched (recommended: a kernel `search` statement), expend N (recommended: `:action expend-N`).
**The top 5,000 is 87.1% playable** (4,345 of 4,989). **Owner, 2026-12-05**: batches aren't limited to the top
5,000; any card no gap blocks is free and goes in a batch, whatever its rank. **Batch 8 done 2026-12-05**
(`docs/reports/2026-12-05-batch-8.md`): 404 gap-free cards to rank 5,610 plus R3's batch-binds cards; 353
written, 51 blocked (23 new rows); 13 wrong found and fixed or blocked before commit, two of them old classes
fixed corpus-wide (star P/T fields, now checked by `tcg check`; "attacking you"); over the old stop rule
(3.7 per 100), none escaped. **Owner, 2026-12-05:** batches resume, each after the gap round that unlocks its
cards; the stop rule is split into escape rate (stops) and first-pass rate (a signal; below, "Two measures");
next: a sweep of the corpus for idioms that compile but miss the rules. The two kernel bugs are fixed in their own
commits: `could_produce` reads last known information (`4e9067ed`; Squandered Resources written); `sum-over` and
`max-over` over players keep departed ones for turn history like `some-player` (800.4i), and `count` takes a
single player, so 13 cards drop the `(except (players) (except (players) q))` workaround. **The top 5,000 is 87.2% playable** (4,351
of 4,989). **Gap round 5 done 2026-12-10** (`crates/tcg-harness/tests/it/gap_round_5.rs`): 8 rows built: umbra
armor, squad (`optional-cost :repeatable`), devour, miracle (`draws … :as-it-happens`, 603.11), hexproof from a
quality, mana that doesn't empty (`add-mana :until`, `keep-mana`), firebending, rad counters (729.1). Left open:
`prose/unspent-mana-becomes`, `prose/hexproof-from-abilities`. **Batch 9 done 2026-12-11**
(`docs/reports/2026-12-10-batch-9.md`): the 160 cards that round unlocked and 240 gap-free ones to rank 5,980; 364
written, 36 blocked (10 new rows); 23 wrong found and fixed or blocked before commit; six new lints, nine engine
fixes. **The top 5,000 is 88.1% playable** (4,394 of 4,989; `scripts/rank-status.py`), and every other card there
waits for a known gap or is quarantined. **Its review found 13 committed cards wrong in ordinary play (fixed): the
escape rule is tripped, so conversion batches pause for the owner's call.** **Gap round 6 done 2026-12-11**
(`docs/reports/2026-12-11-gap-round-6.md`): 611.2e, `move … :is` (what a permanent is or has as it enters), face-down
cards with listed characteristics, assimilate; 4 rows built; the 8 played cards that approximated it exact, 35
written, 5 blocked. **The top 5,000 is 88.3% playable** (4,404 of 4,989). **Owner, 2026-12-11:** one more gap
round (7, with finality counters), then conversion batches resume. **Gap round 7 done 2026-12-11**
(`docs/reports/2026-12-11-gap-round-7.md`): shield and finality counters, renown, replicate, retrace, `must-block`,
`damage-by-toughness`, `skip-step`, `cant-play-lands`, loyalty −X; 159 written, 25 blocked; five engine fixes; three
committed cards corrected. **The top 5,000 is 88.7% playable** (4,425 of 4,989). **Owner, 2026-12-11:** `it` inside `power`/`toughness`
comparisons approved (built, 8 cards), conversion batches resume. **Batch 10 done 2026-12-11**
(`docs/reports/2026-12-11-batch-10.md`): 400 gap-free cards of rank 5,058–6,586; 353 written, 47 blocked (13 new rows); 29
wrong found and fixed or blocked before commit, none by the blind check; eight engine fixes; two new lints. **The top 5,000
is 88.7% playable** (4,427 of 4,989). **Its review found 9 committed cards wrong (8 fixed, 1 blocked; limit 3): the escape
rule is tripped, so conversion batches pause for the owner's call.** **Gap round 8 done 2026-12-11**
(`docs/reports/2026-12-11-gap-round-8.md`, syntax approved by the owner): `:additional (cost …)` on `may-cast` and
`cast-from-top`, jump-start, retrace in the prelude, `:each-object` on a damage source; 23 written, 4 blocked; 15
committed cards corrected (one trigger per damage event, new lint `damage-per-event`); four engine fixes. **The top 5,000
is 88.8% playable** (4,429 of 4,989). **Gap round 9 done 2026-12-11** (`docs/reports/2026-12-11-gap-round-9.md`,
syntax approved by the owner, `:as-spell` too): copies of abilities, `spells-have`, once-each-turn permissions and
alternative costs, modes not chosen (this turn), spree, `:repeat`, pawprints, `:when-spent` mana, `cant-have`,
`attack-tax :player-only`, `one-of` additional costs, `copy-card` casts, `may-cast :as-spell`; 14 rows built. **The top
5,000 is 89.8% playable** (4,479 of 4,989); cards playable 12,865. **Gap round 10 done 2026-12-12**
(`docs/reports/2026-12-12-gap-round-10.md`, syntax approved by the owner): sneak, vote (`:secret`, `extra-vote`),
waterbend, blight, `each-may`, `plus-tokens`, `one-of-colors`, `:kind` ability-cost reductions (power-up and exhaust
too), `:until-your-next-end-step`; 9 rows built, 11 new. 122 cards written, 22 blocked; blind 19: 0 wrong; Opus review
fixed 3 and blocked 2; five engine fixes. **The top 5,000 is 90.3% playable** (4,506 of 4,989); cards playable
12,987. **Gap round 11 done 2026-12-13** (`docs/reports/2026-12-13-gap-round-11.md`, syntax approved by the owner):
riot, unleash, fading, scavenge, champion, detain, conspire, teamwork, mayhem, empower Jace, awaken, `:all-if`, target
`:if`; day and night; disturb, aftermath, cleave; collect evidence, behold, craft (exile costs linked); cipher,
reconfigure; 21 rows built. 361 cards written, 30 blocked; blind 26: 0 wrong; 168 blind scenarios; engine fixes (riot
instances, printed keywords' rules distinct, riot under cant-have-counters). **The top 5,000 is 90.7% playable** (4,527
of 4,989); cards playable 13,348. Next: the owner's call on the next gap round (splice and fuse are deferred to it) |
| Code structure pass | done 2026-12-13 | `docs/archive/opinions/2026-12-13-code-structure.md` (the owner's decisions 1–11). Steps 1–7: the ten family names as file names in the IR, compiler and kernel; one event-pattern matcher for triggers and replacements; dispatchers by subfamily for the compiler's statements, verbs, expressions and modifications and the kernel's verbs, expressions and `State::apply` (the language reference grouped the same way, 670 forms); the bench builds non-incremental in `target/bench`; the gate warns about source files over 1,200 lines (`scripts/file-sizes.py`, 7 today: split each when next touched). Every kernel split A/B benched: no loss. Next (decision 11): a design for a dependency-tracked projection (≈48% of the bench's time is the full recompute), for the owner. **Drafted and decided, then deferred 2026-12-14** by the owner as an early optimization (`docs/archive/opinions/2026-12-13-projection.md`) |
| Architecture and the authoring pipeline | in progress since 2026-12-14 | The section "The architecture and the authoring pipeline" below (its order of work); record: `docs/archive/opinions/2026-12-14-fragarach-merge.md`. One folder, `docs/architecture/`, written from the code, the only design documentation; every other document but this plan and `docs/ROADMAP.md` archived. fragarach (an Oracle-text compiler) brought into the repository; cards drafted by it and reviewed (hand-written cards stay the source; blind scenarios and a blind sample against anchoring; an agreement ratchet in the gate); `tcg query` (DuckDB) over all the data. **Card conversion waits until this is built.** Slice 1 (engine and language): written and reviewed 2026-12-14; its review's decisions (no meaning from `Debug` text, rollback per 734.1, hashes completed with one re-baseline, one total-cost computation) are `engine.state.designed`, to build after the architecture. Slice 2 (principles, cards, authoring, fragarach, verification, tools, web, variants): written and reviewed against the code 2026-12-14, its review's decisions recorded in the sections they change (903.9b exact, peer-to-peer final, `tcg query` layout, escape threshold, gate checks). The archive pass is done (a2e48b91). Now: the fragarach merge, steps 3.1-3.6 and 3.8 done (the baseline, the move, the inputs rewired, the restructure, the tooling, drafts into the pipeline; the final held-out measurement, the split retired); next 3.7, judging the disagreements |

## Starting a session on this plan

- Read this file, then `docs/archive/reports/2026-12-01-implementation-facts.md` (what is implemented, with
  evidence) and the paper "What formalizing Magic's card text taught us" (claude.ai artifact
  `Wx8vS9yt71PiSukfPFoPB5`; its per-family form counts are IR variant counts, see step 8b and
  `docs/reports/2026-12-02-step-8b-form-counts.md`).
- `CLAUDE.md` and the skills (`card-conversion`, `code-search`, `cr-lookup`, `test-loop`) still hold for
  how to work.
- Inputs already collected for this plan:
  - forms that compile and do less than their rule says: `docs/ROADMAP.md`, "Latent defects" (input to
    step 1d);
  - the last two-ways run: 14 texts with code of different meaning, 28 written differently
    (`python3 -I scripts/template-cards.py --two-ways`; input to step 2);
  - corpus accounting (2026-12-01): 9,689 playable, 3,460 blocked by a known gap (1 gap: 3,163; 2: 268;
    3+: 29), 19,262 with no known gap, 84 quarantined; method in the facts report, §7.

## How to read this plan

- Every task is stated as a rule or a class. Where a named card, gap or form appears, it is labelled
  "past instance" and is there only to explain the class. Never treat it as a target. A change that fixes
  a named case without fixing its class is rejected.
- Fixes live in the compiler, kernel or prelude, never keyed to card names or gap ids. Check before each
  commit: `rg -i` for any card name or gap id you touched must find nothing new under `crates/`.
- Before implementing any check, write at least 5 probe cards of your own in its class, including some
  that must still compile. None of them may be a named past instance. Commit them as tests and list them
  in your report.
- Acceptance is always measured over the whole corpus. Report every card a change affects, never only an
  example.
- Where this plan gives no syntax, file format or name, propose one; don't pick it silently. The owner
  owns the design decisions: where the plan says "propose", stop and ask.

## General rules

- One step per commit (or a small series). `scripts/check.sh commit` must pass on every commit.
- Don't run anything expected to take more than about a minute in the foreground. Run it in the
  background or split it. If a command suddenly takes much longer than usual, assume something is wrong
  and stop to investigate.
- Don't change the meaning of existing forms beyond what this plan says. If a step seems to need that,
  propose it.
- Every number you report comes with the query or command that produced it.

## Phase 0: gate (no new conversion batch until steps 1 and 2 are done)

### Step 1. The compiler refuses meanings it can't guarantee

Rule: a card must not compile if any part of it can silently mean something other than its text says.
Four classes:

- **1a.** A numeric variable used with nothing in scope that sets its value.
- **1b.** A binding that is never read.
- **1c.** A definition parameter that the definition's body never reads.
- **1d.** A form that has an effect in some contexts and silently none in others.

For each class:

1. write the probe cards first, then the check;
2. recompile all playable cards and report every card refused, grouped by cause;
3. fix each refused card, or move it to blocked with a gap row that states the rule it needs.

Decisions for 1b (amendment 1):

- `_` marks a binding as unused on purpose, and is allowed **only where the grammar requires a name**:
  binders whose position is mandatory, such as the object named by a trigger pattern
  (`(dies _x (is this))`). The owner has the final word on the `_` syntax.
- An unused `let`, `choose` or `as` binding stays a hard error with no marker: remove the binding.
- Before proposing the syntax, report real counts, separately: unused bindings in positions where a name
  is mandatory, and unused optional bindings. **Stop for the owner's decision there.**
- **Decided 2026-12-01 (the owner):** a bare `_`, never bound, any number of times in one scope; reading
  it is an error. A pair option whose name isn't read is written `(_ PRED)` (`:source (_ PRED)`), so no
  form changes shape. Counts it was decided on (`TCG_UNUSED` instrument over 9,341 card files, removed
  after): unread names in mandatory positions 4,826 (pattern objects 4,034, cost parts 720, `for-each`
  32, `some-player`/`max-over` 28, `activates` 12); in pair options 896; optional (removed, no marker) 101
  (player-pattern names 80, `as` 15, `:amount` 6); in the prelude's own bodies 321 per expansion. No unread
  `let` or `choose`. Step 1c, measured again when its check was written (the first count skipped
  keywords' `(NAME TYPE)` parameters): 7 of 138 definitions have a parameter their body never mentions,
  all keywords whose arguments the kernel reads (kicker, multikicker, morph, megamorph, disguise,
  foretell, deck-up-to); none is dropped.

Decisions for 1d:

- Separate what the rules define from what is a gap. Some no-ops are exactly what the Comprehensive Rules
  say (transforming a permanent that isn't double-faced, 701.27d; a spell whose only target is now
  illegal, 608.2b). The class to refuse is "no effect where the Comprehensive Rules say there should be
  one".
- Audit every compiled form and every option that can be a no-op, and tag each: a rules-defined no-op
  (kept, rule cited), or a gap (made to work everywhere, or refused at load time with a reason).

Past instances, for understanding only: an X that compiled to 0; a definition that took a player and
ignored it; an option that worked on stack abilities but not on mana abilities.

### Step 2. Resolve every way the corpus says one text two ways

Rerun the two-ways scan in the background. Its list is a lower bound: it finds identical Oracle texts
only; texts worded differently that should share code need step 3 first.

- **Different meaning:** for every Oracle text converted with code of different meaning, decide which is
  right from the Comprehensive Rules and the rulings, fix every card using the wrong version, and add a
  scenario that tells the two apart.
- **Same meaning, different form:** for every such pair, say whether one form makes another redundant.
  Propose the merges with their codemods; don't apply them.

Report the full lists, not a sample.

### Checkpoint A (after steps 1 and 2)

Report briefly:

- cards refused by each new check, and why;
- the list of context-dependent forms and what was done with each;
- how each conflict was resolved;
- proposals waiting for the owner.

Then wait for the owner's go before phase 2.

## Phase 1 (alongside phase 2, once Checkpoint A is approved)

### Step 3. Mechanical equivalence

Make IR comparison ignore argument order wherever order doesn't change meaning. Never reorder
instructions where order matters (608.2c). First propose the list of forms treated as order-free, and
wait for approval. The proposal also lists, separately, binding a value with `let` against reading it
inline (seen in the blind checks: 20 of 61 pairs differed in IR, all meaning the same). Then recompare
every blind pair on record and report how many differences remain and why.

### Step 4. Per-card verification record

- A committed record with one row per card per check run: card, date, commit, kernel commit, language
  version, the card's normal-form hash, check (gate / blind / scenario / xmage / audit), result, error
  class, tokens, batch. Propose the file format and the error-class list before writing it.
- **The language version is derived, not numbered** (amendment 2): a hash of the normal form from step 3
  in a stable serialization (not the IR's derived `Debug` text, so a change in how the IR is represented
  doesn't look like a change in meaning). A card's own hash says whether its meaning changed; the corpus
  version is a hash of the prelude's compiled definitions and the form signature table. Formatting-only
  rewrites change neither.
- **Every row records the kernel commit.** A kernel change can change a card's meaning without changing
  its IR. Rows older than a kernel change to code that a card's forms depend on are stale for the audit.
  If forms can't be mapped to kernel code precisely, propose the approximation to use.
- Backfill everything already known. From then on every batch and every check writes its rows. Nothing
  about verification may live only in uncommitted folders or in prose.

### Step 5. Baseline audit

Choose 100 cards at random from playable cards with no blind check and no scenario on record; record the
seed. Run the full process on each (blind translation, plus scenarios written from the Oracle text,
rulings and rules only). Report the cards found wrong, each with its error class and rule, and the error
rate with a rough interval. Fix the wrong cards; for each error class found, say whether a compile-time
or load-time check could refuse it. That rate is the baseline for phase 2's stop rule. Expected cost:
about 1.3–1.5M tokens (12–15k per card written, checks included).

### Step 6. Runtime invariants

In a checked build used by the random games in `check.sh`, assert after every action:

- cards are conserved across zones;
- state-based actions reach a fixed point;
- every player reference resolves to a player still in the game;
- a reference whose object changed zones is either read through the last-known-information or
  new-object forms (`was`, `new-object`; 608.2h, 400.7) or found illegal through the target-legality path
  (608.2b), and is never read as if it were the new object.

Propose any further invariants the Comprehensive Rules justify. Report the time added to `check.sh`, and
every violation found with a seed that reproduces it.

### Step 7. Classify the gaps

Fill the cost class of every open gap row (prelude / ir-form / kernel / card-model). Report counts per
class and the cards each class blocks. **Done 2026-12-02:** `docs/reports/2026-12-02-step-7-gap-classes.md`
(the classes' meaning, counts, the 10 cheapest rows, a reason per row).

### Step 8. Smaller fixes

- **8a.** Scenarios can state which player makes each choice, for any number of players. **Done
  2026-12-02:** `docs/reports/2026-12-02-step-8a.md`.
- **8b.** Write down in `docs/` that the paper's per-family form counts were IR enum variant counts, and
  give the real breakdown (from `docs/language-reference.md`: 423 compiled forms + 137 prelude
  definitions = 560). **Done 2026-12-02:** `docs/reports/2026-12-02-step-8b-form-counts.md` (recount:
  423 compiled + 139 prelude = 562; the paper's Verb 62, Pred 62, Mod 86, EventKind 33 are the IR enums'
  variant counts).

## Phase 2: the final leg

**Order:**

1. cards in decklists the owner provides, if any;
2. then by Commander play (Scryfall `edhrec_rank`, ascending; cards with no rank last).

**Milestones (decided 2026-12-02 by the owner).** The top 5,000 cards by play rank is a **first
milestone, not a finish line**: correctness is never traded for reaching it. Then the cutoff moves down
(7,500, 10,000, …).

**Gap weighting (decided 2026-12-02 by the owner).** Gaps are ranked by the cards they alone block
within the current cutoff (`scripts/gaps.py rank` counts the cards each row alone blocks over the
whole corpus; a cutoff option is still to add); prelude then ir-form rows
first, a kernel row only where it unlocks several cards. Gap rounds are interleaved with conversion
batches.

**The lean pipeline (approved 2026-12-02 by the owner).** Converters work from packets
(`scripts/batch-packets.py`: the draft, rulings, and under each TODO the nearest converted cards' code
with the reference entries of its forms), check their share with `scripts/batch-check.py` once or twice,
budget about 3–5 tool calls per card, and put a card needing research on a `HARD` list for a second,
Opus pass; no per-card XMage lookups (card-conversion skill, section 14). **Batch 2 trials it** with
Sonnet converters and Opus for the blind check and judging, compared with batch 1 on tokens per card,
tool calls per card, wall time and blind error rate; it is kept if the stop rule holds.

**Batch protocol (about 100 cards a batch):**

- conversion, a blind check on about 15% of the batch, scenarios;
- every result goes into the verification record;
- every new gap gets a row with its cost class.

**Stop rule** (superseded 2026-12-05, kept as a record): if the blind check or scenarios in one batch find more
than max(2 × baseline rate × batch size, 3) wrong cards, stop converting. Classify the errors and propose a
compile-time or load-time check that would refuse the class (not the cards). While waiting for the owner,
phase 1 steps may continue, but no new conversion. A new class of error gets a check, not more review.

**Two measures** (the owner, 2026-12-05: "mistakes are happy incidents"):

- **Escape rate, the stop:** a card found wrong *after* its batch's commit (a later review, an XMage test, a
  scenario, a blind sample of committed cards). More than max(2 × baseline rate × cards committed, 3) since the
  last report stops conversion, as the old rule did.
- **First-pass rate, a signal:** wrong cards the pipeline catches before commit (review, blind check, judge,
  scenarios). Over 3 per 100 doesn't pause anything: each class found gets a lint, a `tcg check` rule, a
  compile-time refusal or a skill lesson, and a sweep of the committed corpus for the same shape.

Conversion batches follow the gap rounds: a round closes a cluster, then a batch converts the cards it unlocked
with any other gap-free cards (any rank), through the full pipeline.

**Checkpoint B** (after the first 5 batches, then every ~1,000 cards), five to ten lines plus tables, no
narrative:

- cards written / blocked / refused;
- tokens per card written, including checks;
- error rate against the baseline, by error class;
- new gaps by cost class;
- top 10 open gaps weighted by play rank;
- proposals waiting.

## The architecture and the authoring pipeline (decided 2026-12-14)

Card conversion waits until this is built. The decisions are in `docs/architecture/` (each marked **Designed** with
its date); the record of how they were reached is `docs/archive/opinions/2026-12-14-fragarach-merge.md`. Order, each
a commit through the gate:

1. **The architecture folder** (`docs/architecture/`): written from the code and reviewed in two slices. Done
   2026-12-14.
2. **The archive pass.** Every other design document to `docs/archive/`; code comments, `cargo cr` notes, skills and
   `CLAUDE.md` cite the folder by id (`arch: engine.events.batch`). Done 2026-12-14 (a2e48b91).
3. **The fragarach merge** (`fragarach.merge`, `tools.fragarach`), fragarach frozen at `7575e55` (its `65e3bd0` adds
   only a reply document):
   1. *Baseline at the source*: run its full gates there; keep the hashes of its outputs on its pinned input.
      **Done 2026-12-14**: reproducible byte for byte over two runs (11,924 files), 11 minutes;
      `docs/reports/2026-12-14-fragarach-baseline.md`, outputs in `target/fragarach-baseline/`.
   2. *Move, unchanged in behaviour*: the kept files into `fragarach/`, `tcg fragarach setup` and `build`; the same
      outputs byte for byte. **Done 2026-12-14**: 11,795 of 11,807 files identical, the other 12 equal but for parse
      times, absolute paths and the engine commit; `docs/reports/2026-12-14-fragarach-move.md`.
   3. *Rewire the inputs*: `scripts/corpus.py`, the split from the salts, outputs in `target/fragarach/`; identical on
      the pinned input, then switch to our corpus and report what moved. The lexicon is rebuilt from the work set only
      and the ambiguity outcome added (`fragarach.measure.split`, `fragarach.grammar.parse`). **Done 2026-12-14**:
      identical on the pinned input (94436329); our corpus adds 9 cards and moves nothing else; the work-only lexicon
      costs dev 1.3% of its conversions (the leak closed), agreement unchanged (work 90.4%, dev 90.6%); 22 ambiguous
      work sentences; `docs/reports/2026-12-14-fragarach-rewire.md`.
   4. *Restructure, pure moves*: modules by layer, `Engine.hs` by family, one executable; identical outputs.
      **Done 2026-12-14**: one package, the library by layer, one `fragarach` binary with eight commands; every output
      identical but the engine commit line. `Engine.hs` is six modules, not ten: two recursive groups would need
      `.hs-boot` files (the owner's call); `docs/reports/2026-12-14-fragarach-restructure.md`.
   5. *Tooling*: the hook, the code-search skill, `code-map.py`, `file-sizes.py`, the new-machine setup; the gate step,
      skipped loudly without the toolchain (target under 30 s). **Done 2026-12-18**: Haskell is code to the hook and a
      language server (`fragarach-hls`), the grammar is text; the code map and the file sizes cover `fragarach/`; the gate
      builds the grammar and passes and runs the 27 laws (5 s warm; the owner's interim step until the judged list of
      step 7); `docs/reports/2026-12-18-fragarach-tooling.md`.
   6. *Into the pipeline*: drafts in the packets, `drafted-by` on the record, refusals mapped to gap rows. The owner's
      decisions (2026-12-18): **step 8 is taken first**, so that drafts cover every card, not only work cards (a third of
      the top 5,000 we lack is dev or held-out); a draft is **comments in the `.card`** (`;; drafted-by fragarach@COMMIT
      tier T` at the top; under each ability its Oracle text, a `;=` line of the English said back, and `; TODO` with
      the reason where it refused); `drafted-by` is a **14th column** of the record (`drafted`, empty in older files); the
      refusal reasons map to gap ids in **`fragarach/gap-map.tsv`** (reason, gap id or `NEW:kind/name`, note), filled by
      judgement with new rows for the owner, and `draft` reports any reason without a row. Measured that day (a script
      over `target/fragarach/build/engine/work.tsv`): of the 305 work cards of the top 5,000 we lack, about 10 get a draft
      `tcg check` accepts; of the top 7,500's 918, about 195. In the top tier the refusals, mapped to gaps, are what helps.
      Further decisions (owner, 2026-12-18, after step 8): the gap map also takes **`fragarach`** (our language says it,
      fragarach lacks the case) and **`mixed`** (one reason, several constructs: the note names each card's row); the
      `;=` line is **plain English**, not fragarach's tokens; registry rows the mapping found wrong are **fixed in the
      same commit**. Of the 114 backend reasons met in the top 7,500 (172 cards): 75 `fragarach`, 33 an existing row,
      6 `mixed`, none new. **Done 2026-12-18**: `tcg fragarach draft`, `convert --tags`, the tier, the packets
      (`batch-packets.py`), the 14th column, the map, the registry fixes; on our corpus with every card work, 9,272 of the
      19,154 cards we lack get an accepted draft; the top 7,500's 1,331 drafted in 15 s: 211 clean, 57 flagged (27 only
      for each/all/every said as a plural: the owner's call), 1,063 refused; `docs/reports/2026-12-18-fragarach-drafts.md`.
   7. *Judge the disagreements* (about 490 cards): equivalent, its error (a fix by class), or ours (an escape).
   8. *The final held-out measurement* (D4) on the split as drawn, then the split is retired. **Done 2026-12-18**:
      held-out in-scope sentences 86.1% parsed, 83.0% round trip (dev 86.3%, 83.3%; work 87.8%, 84.4%);
      `docs/reports/2026-12-18-fragarach-final-heldout.md`. Retired by the owner's choice (2026-12-18): **every card is
      on the work side**, the dev and held-out steps leave `run.sh`, and `split.json` stays as the record of the measurement.
   9. *A trial batch* (`authoring.designed.trial`), then archive `../fragarach` read-only.
4. **`tcg query`** (`tools.query`).
5. **The engine changes decided in review** (`engine.state.designed`, `variants.commander.return`) and **the gate
   changes** (`verification.gate.designed`), each its own commit; the golden hashes are re-baselined once.
   Done ahead of order (2026-12-18, after profiling the page's start: Debug formatting was most of it): "no meaning
   read from `Debug` text" and "the hashes are completed once", the one re-baseline (f6222f27, b0ecac90, 8afa1481,
   7828556d). Still to do: rollback per 734.1, one total-cost computation, the writer principle, the Commander return,
   the gate changes.

## Not in this plan

An explicit binding-time field in the IR, and a second model family. Bring them up only if phase 2's
error data shows timing errors that the phase 0 checks can't catch.
