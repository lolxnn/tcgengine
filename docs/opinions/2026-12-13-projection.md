# Reusing the projection: a draft (2026-12-13)

A draft for the owner (decision 11 of `2026-12-13-code-structure.md`): how to stop recomputing the projection (613)
when nothing it reads has changed. Nothing here is built; the questions at the end are the owner's.

## What happens now

`Game::projection_now` (`chars/mod.rs`) caches one projection keyed by the log's length. Every event appended makes
the cache stale, so after every batch the next read of a characteristic recomputes everything
(`chars/project.rs::project_now`): base characteristics of every object in every projected zone, every static ability
instantiated again at every layer and every pick (613.8), the dependency trials, and the final rules. The profile
after `8f6ba3f7` puts this at **47.9%** of the bench's time (`instantiate` alone 31.0%).

## What a recompute produces: measured

A temporary build (reverted, not committed) compared each recomputed projection with the one it replaced, and
recorded the kinds of events applied in between. 20 games each, one thread:

| Pool | Recomputes | Fast path (no statics, no effects) | Projection unchanged |
|---|---|---|---|
| the bench's frozen pool (1,302 cards, 2026-11-20) | 43,255 | 1.6% | **85.0%** |
| the whole current pool (≈13,300 playable cards) | 35,154 | 1.6% | **85.2%** |

So about 85% of the work behind half the bench's time computes what was already known: an upper bound near 40% of
all time. The batches that change nothing are mostly steps beginning, tapping, mana added and spent and the pool
emptied, damage, life loss, attacks and blocks, a target chosen, an ability activated. The batches that change
something are moves (0.4% unchanged), draws, abilities put on or removed from the stack, effects created or ended.

**A fixed list of harmless events would be wrong.** On the frozen pool, a list of 28 event kinds covers 84.0% of
recomputes and missed 26 changes; on the current pool the same list missed 292, 279 of them at "a turn began"
(statics that read whose turn it is, which the frozen pool hardly has). "Tapped", "life", "the step" are all things
a static's condition can read ("as long as it's untapped", "as long as you have 30 or more life", "during your
turn"). Whether an event matters depends on the statics on the board, so the design tracks what they read.

## The proposal: reuse by footprint

1. **What an event writes.** A `Footprint` (a bitset of state categories) and `fn writes(&Event) -> Footprint`,
   beside `State::apply`, whose subfamily files already group the events by what they change. Categories, for a
   start: objects in zones; tapped and other permanent status; damage marked; counters; faces and status (face down,
   transformed, prepared, phased); control and attachment; effects and delayed triggers; life; player counters and
   designations; mana pools; stack data (X, modes, targets); turn, phase and step; combat; votes and records;
   paid-to-ignore (116.2d). An event the function doesn't know writes everything.
2. **What the projection reads.** Two parts:
   - its own fixed reads: what `base_chars`, the counters, the layers and the final pass read (objects in the
     projected zones, faces, counters, control, attachments, effects, timestamps, phasing, the ignore list);
   - the reads of what it instantiated: each static ability's condition, affected set and amounts, and each
     recorded effect's, from a static analysis of the IR, `fn reads(&Expr) -> Footprint` (and for predicates).
     Computed once per ability when the card database loads, not per recompute. Anything the analysis doesn't
     know reads everything. A turn-history read (`this-turn`, `cast-before`) reads the log, which every event
     writes: such a static recomputes after every batch, as now.
3. **The cache.** The projection is kept with its footprint. After a batch, if what the batch wrote and what the
   projection read are disjoint, the same projection (the same `Arc`) is re-keyed to the new log length instead of
   recomputed. What a trigger looks back at (603.10) and last known information (608.2h) are unchanged: they hold
   that `Arc` already. Hypothetical projections (614.12) stay uncached.
4. **The safety net.** In checked mode (`Game::set_checked`, the runtime invariants of phase 1 step 6) every reuse
   also recomputes and asserts that the two are equal. It is on in the gate's random games (over the whole current
   pool), every scenario and `tcg xmage`, so a missing read in the analysis fails a test instead of a card being
   played wrong. The standing rule "never approximate" holds: a footprint can only be too wide (slower), never too
   narrow (caught).

What it saves, roughly: the measured harmless batches are 84–85% of recomputes. Boards with statics that read
tapped status, life or the turn lose some of that. A guess before building is 60–80% of recomputes reused, and
25–35% of all time saved, so a bench well above the current ~11,400. The first build step measures it.

## Order of work

1. `reads` over the IR, with a test over the whole corpus: every static ability gets a footprint, and the
   number that falls back to "everything" is reported (the coverage of the analysis).
2. `writes` beside `State::apply`, and the fixed reads of the projection, written down with the functions that do
   them (a test fails when `project_now` grows a read the list doesn't name, if one can be made; otherwise review).
3. The cache and the checked-mode comparison; the gate's random games, scenarios and XMage run checked.
4. The bench, A/B as for the refactor, and a new baseline.

Later, and separately: a cheaper recompute for the batches that still need one (`instantiate` re-reads every
ability's definition at every pick; `statics_of` and `unhidden` per card can be memoized), and per-object
recomputation (hard: one anthem changes every creature, and 613.8's dependencies are global).

## The bench pool (asked by the owner on 2026-12-13)

The bench draws its decks from a pool frozen on 2026-11-20 (1,302 cards); about 13,300 cards are playable now. Every
speed number so far (the `Arc` change, the day/night fix, the refactor's A/B) was measured on that pool only. The
gate's 150 random games run over the whole current pool, and the scenarios and XMage tests too, but they check
correctness, not speed. A slowdown only newer cards cause would not be seen. For this design the two pools agree
(85.0% and 85.2% unchanged), but the turn-history case shows they don't always.

## The owner's decisions (2026-12-13: "go with your picks")

1. **Footprint reuse**, as proposed; the cheaper recompute may follow.
2. **The checked-mode comparison is on in the gate** (random games, scenarios, XMage); moved to `check.sh deep` if
   it costs too much once the reuse has proved itself.
3. **Coarse categories to start**, refined where the measurement shows reuse lost. Coarse here still separates what
   the projection always reads from what most events write, or nothing would be reused (every projection reads the
   objects in zones; a tap would then invalidate it): zones and cards (what `base_chars` reads: objects in zones,
   faces, counters, control, attachments, phasing), permanent status (tapped, damage marked, combat roles, targets),
   players (life, player counters, designations), mana pools, the turn (turn, phase, step, active player), effects
   (effects, delayed triggers, paid-to-ignore), history (the log: every event writes it), and everything else.
4. **A second bench on the whole current pool**, beside the frozen one: the gate enforces the frozen bench as now
   and reports the current-pool one, for information at first.

## Questions for the owner (answered above)

1. **The approach:** reuse by footprint as above; or first the cheaper recompute (memoizing the definitions, a
   smaller and safer gain); or per-object recomputation (larger, much harder to get right)?
2. **The checked-mode comparison:** on in the gate's random games, scenarios and XMage (slower gate, every reuse
   proved there), or only in `check.sh deep`?
3. **The categories:** the list in step 1 of the proposal, or coarser (objects, players, turn, everything else) to
   start, refined where the measurement shows reuse lost?
4. **The bench pool:** refresh the frozen pool to the current playable cards (a new baseline), add a second bench on
   the current pool beside it, or keep it as it is?
