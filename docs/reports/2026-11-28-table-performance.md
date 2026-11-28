# The table's performance regression (2026-11-28)

The owner saw the simulator slow down after the table's redesign (`44a4c5f5`, web.md §6.4 "The table's
regions"). Measured, found and mostly fixed the same day.

## How it was measured

`scripts/page-profile.mjs` runs watch mode in headless Chromium over CDP with `Math.random` seeded, so two
builds play the same games (both reached turn 7 in 30 s), and reports frame times, Long Animation Frames,
Chrome's counters (`Performance.getMetrics`) and a sampled CPU profile. The "before" build is the page of
`7c929053` built in a git worktree with the current engine files copied in, so only the page differs.
Claude in Chrome can't run the DevTools profiler (no CPU profile or trace); its page scripts can read the
timing APIs (Long Animation Frames, `PerformanceObserver`), which is how the browser side was cross-checked.

## Numbers (30 s of watch mode, 1440×900)

| | before (`7c929053`) | regressed (`fd477763`) | fixed |
|---|---|---|---|
| frames drawn | 1806 | 1052 | 1780 |
| frame time p95 / p99 | 16.8 / 16.8 ms | 66.7 / 216.6 ms | 16.8 / 16.8 ms |
| frames over 50 / 100 ms | 0 / 0 | 101 / 17 | 5 / 0 |
| long animation frames | 0 | 190 (16.5 s) | 12 (0.9 s) |
| style recalculation | 0.4 s | 13.5 s | 4.6 s |
| layout | 0.13 s | 3.4 s | 1.1 s |
| script | 0.23 s | 0.32 s | 0.24 s |

## What it was

Script didn't change: the same 1,192 `getBoundingClientRect` calls (the animations, `lib/animate.ts`) in
both builds. Each forced layout cost a hundred times more (0.4 ms against 51 ms, with the same 290 layout
objects), and most of that was style recalculated inside layout: the cards are sized by their containers,
so whatever makes the browser lay a container out again (at a trial size, to measure it) restyles every
card under it. Three causes, each confirmed by switching it off (`PROF_CSS`) and by a bisect of the
redesign's files:

1. **`Split`'s regions were grids with `auto` tracks**, which measure their content; with Splits inside
   regions, every forced layout measured the whole table again. Now a region is a block, its content its
   whole height (`block-size: 100%` of the track's definite height). The largest gain.
2. **`min-content` floors** (the hand row's, the question's) measured the hand row on every layout. Now
   lengths from the control tokens, checked at every size of `/dev/sizes`: the main answer stays visible.
3. **`.in:has(> .ph.strip)`** (Seat) re-checked the pane on every card's class change. The header's form
   is now decided by the pane (`--ph-axis`, a container query in Seat), the header follows it.

Ruled out by measurement: the scroller's fade (a scroll-driven animation of custom properties), the
inheritance of the layout's custom properties, the stack's region, layout containment, DOM churn
(attributes, nodes), container resizes during play, the hand row's container.

## What is left

Style recalculation is still 4.6 s against 0.4 s (frames are back to the old ones; the cost is CPU, in
headless software rendering). Not found yet: the next step is Blink's own layout tracing, or a bisect of
the remaining structure (the nested Splits themselves). On a 360×640 phone with four players the
opponents' lands are squeezed (the board's height): a phone design question, not this regression.
