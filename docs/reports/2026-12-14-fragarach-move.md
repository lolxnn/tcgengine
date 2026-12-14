# fragarach moved into this repository (merge step 3.2), 2026-12-14

Step 2 of the merge (`docs/MASTER_PLAN.md`, "The architecture and the authoring pipeline"; `arch: fragarach.merge`):
the kept files in `fragarach/`, `tcg fragarach setup` and `build`, the same outputs as the baseline
(`docs/reports/2026-12-14-fragarach-baseline.md`).

## What moved

- `git archive 7575e55` of `grammar/ generated/ harness/ passes/ bin/ tracker/ inputs/{manifest.json,split.tsv}`,
  `toolchain.json bootstrap.sh env.sh run.sh pyproject.toml uv.lock` into `fragarach/`, in their old layout (82 files).
  Left out as the design drops them: `analysis/`, `vendor/`, `results/` (now git-ignored, regenerated), `bin/q` and
  `harness/q.py` (`tcg query` replaces them). Its documents, `CLAUDE.md`, `GENESIS.md`, README and CI workflow (at
  `65e3bd0`, which adds the reply) went to `docs/archive/fragarach/` as records.
- The bulk file (`inputs/oracle_cards-20261130220158.jsonl.gz`, 25.6 MB, sha256 in the manifest) is copied in and
  git-ignored; step 3 reads it through `scripts/corpus.py` instead.
- Changed, paths only: `env.sh` (the toolchain at `../.toolchain`, the venv inside it), `passes/cabal.project` (the
  `gf-core` source path), `harness/convert.py` and `run.sh` (our `tcg` is `../target/release/tcg`), `run.sh` creates
  `results/` (no longer tracked), `.gitignore`.
- `tcg fragarach setup | build | measure` (`crates/tcg-cli/src/fragarach.rs`) runs `bootstrap.sh`, the two build
  scripts, and `run.sh`.

## Result

- `SKIP_HLS=1 tcg fragarach setup` on an empty `.toolchain/`: every download's sha256 checked, 2 min 49 s, 3.8 GB
  (the old 5.9 GB held HLS and the caches of many builds).
- `tcg fragarach build && tcg fragarach measure`: 17 min 9 s, of which the first build of the Haskell dependencies is
  about 6.
- **The same outputs.** Of the 11,807 files both runs wrote to `results/` and `build/` (without the bytecode and
  Haskell build caches), 11,795 are byte-identical, `Oracle.pgf` among them. The other 12 differ only in what records
  the machine, and are equal once it is removed (`frag-normcmp.py`, below): the parse time stored in each record of
  the parse cache `parsed.jsonl` (the baseline's cache was older, so its `parsed_now_train.txt` is empty and this one's
  is not), the absolute source path GF writes into each `.gfo` (one length byte and the path), the absolute card path
  in `build/engine/work.tsv`, and the engine commit line of `convert_*.tsv`. Every count is unchanged: 4,644 of 5,137
  on work and 811 of 895 on dev have the same normal form as our card.
- 15 files of the baseline's `build/` are not written by `run.sh` at all (leftovers of earlier sessions there:
  `abilities_heldout.tsv`, `full_work.ir`, `run.log`, probes, `measure_heldout.json`, ...).

The comparison scripts (`frag-hash.py`, `frag-compare.py`, `frag-normcmp.py`) were session scratch; the acceptance
check of steps 3 and 4 is rewritten from their rule: hash every output, drop timing fields, the bytecode caches, the
engine commit and absolute paths, then compare.
