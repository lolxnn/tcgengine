# Gap round 10: handoff to finish and merge (2026-12-13)

The prompt for the next session, as given:

```
Finish gap round 10 and merge it to master.

The round is committed on branch `wip/gap-round-10` (commit c5850df9). It wasn't merged because
`scripts/check.sh commit` passed every step except the bench: 80–82% of the 8,463 baseline,
against an 85% floor. The old machine was busy (Spotlight indexing). Back to back there, the
previous master build (c17e2b39) swung between 5,912 and 8,587 decisions/s, while the round's
build held near 6,840. So it's unknown whether the round really costs a few percent.
The round's record is docs/reports/2026-12-12-gap-round-10.md.

1. `git fetch && git switch wip/gap-round-10`. Set up the machine if needed (memory note
   "new machine setup": nextest, ast-grep, the XMage sparse clone, etc.), then
   `cargo build --release -p tcg-cli -p tcg-lsp`.
2. Run `scripts/check.sh commit` on a quiet machine and read its exit code.
3. If it exits 0: `git switch master && git merge --ff-only wip/gap-round-10 && git push`,
   then delete the branch locally and on origin.
4. If only the bench fails: compare against the previous master build under the same
   conditions. Build c17e2b39 in a worktree outside the repo with its own CARGO_TARGET_DIR,
   then alternate `tcg bench --games 80 --pool scripts/bench-pool.txt` runs between the two
   builds, each from its own checkout.
   - If the round is really slower, profile the round's kernel changes and fix the cost.
     Suspects: `targets_possible` in cast/check.rs (the new known-variables check), the sneak
     fallback in `cast_check`, `ability_cost_change`'s kind lookup, and the vote and sneak
     bookkeeping in state.
   - If it isn't slower, the baseline no longer fits this machine. Ask me before running
     `scripts/check.sh bench --save`.
5. Commit only when the gate itself exits 0. Never commit web/package-lock.json. Squash
   the WIP commit into a normal round commit: "Gap round 10: sneak, vote, waterbend,
   blight, …", with the usual Co-Authored-By line.
```

Left for the owner: Pyrrhic Strike's syntax question (see `docs/ROADMAP.md`).
