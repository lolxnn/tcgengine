# fragarach baseline at the source (merge step 3.1), 2026-12-14

The acceptance reference for the merge's next steps (`docs/MASTER_PLAN.md`, "The architecture and the authoring
pipeline", step 3; `arch: fragarach.merge`).

## What was run

- fragarach at `65e3bd0` (its code is `7575e55`'s; `65e3bd0` adds only `docs/design/engine-agent-reply.md`), in its
  own folder, on its pinned input (`inputs/manifest.json`), macOS arm64, `WORKERS` 12.
- `./run.sh` (the training side: every stage except the held-out measurement, which stays unread until merge step
  3.8), with our engine at `a2e48b91` for the conversion check.
- Twice. Wall time 10 min 50 s and 11 min 4 s (`time`); about 23 CPU-minutes each.

## Result

- **Reproducible**: the two runs wrote the same bytes in all 11,924 files of `results/` and `build/` (205.5 MB),
  timing lines removed (`seconds`, `*_s` keys). So the move (step 3.2) can be held to byte-identical outputs.
- **The committed `results/` were stale**: 11 tracked files differ from fragarach's last commit by small counts
  (a few sentences parsed or references bound differently, the engine commit). Its commit message said the gates had
  not been run on the last grammar change; this run is the baseline, not the committed files. fragarach's tracked
  files were restored afterwards; it stays frozen.
- **Headline numbers** (`results/convert_*.tsv`, `total_work.tsv`):

| | work | dev |
|---|---|---|
| cards with text | 21,854 | 3,871 |
| cards with a full IR | 15,285 | 2,641 |
| cards converted to our card language | 11,734 | 2,020 |
| accepted by our engine (`tcg check`) | 11,527 | 1,980 |
| accepted, and we have the card | 5,137 | 895 |
| same normal form as our card (`tcg ir --normal`) | 4,644 (90.4%) | 811 (90.6%) |
| cards read back from the IR file | 21,854 of 21,854 | 3,871 of 3,871 |

These equal the numbers fragarach reported against our `06895882`: the commits between change no card meaning.

## Where it is kept

`target/fragarach-baseline/` (git-ignored, 234 MB): `results/`, `build/` (without the Haskell and cabal build trees),
`hashes.tsv` (path, sha256, bytes; timing lines removed: the comparison for step 3.2), `run.log`, `commits.txt`.
The hashing script is short and will be rewritten as the merge's acceptance check; its rule is the one above.
