# Gap round 11: handoff (2026-12-13)

The round is done and committed on the local branch `gap-round-11` (not pushed). The round report is
`docs/reports/2026-12-13-gap-round-11.md`.

`scripts/check.sh commit` passes every step except the bench: 6,170 decisions/s, 72–73% of the 8,463 baseline (floor
85%). It was measured while other CPU-heavy work was running, so the number isn't trusted. The owner chose to measure on
a quiet machine before merging.

## Next session

1. On a quiet machine: `scripts/check.sh bench`.
   - **At 85% or more:** run `scripts/check.sh commit`. On exit 0, squash the branch into one round commit (as for
     round 10), fast-forward master, push, and delete the branch.
   - **Still about 73%:** a round 11 change slowed the engine.
     - Suspects: the day/night check after each batch (`crates/tcg-kernel/src/daynight.rs`, `after_batch`), the
       reconfigure check after each batch (702.151b, `frames/events.rs`), the encoded-cards table, and the exile-cost
       links.
     - The four builder worktrees (`.claude/worktrees/agent-*`, each with its own build) let each bundle be benched
       alone.
     - `AbilityInst::ident` (printed keywords hashed, no allocation) was measured: it isn't the cause.
2. Remove the builder worktrees and their branches (`worktree-agent-*`) once the round is on master.
