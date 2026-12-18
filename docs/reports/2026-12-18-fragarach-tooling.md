# fragarach merge step 5: tooling (2026-12-18)

Step 3.5 of `docs/MASTER_PLAN.md` ("The architecture and the authoring pipeline"). Before it, the branch
`plan/fragarach-architecture` was checked on a second machine (Linux x86_64) and master fast-forwarded to it (97633ef4).

## The branch on a fresh machine

- `scripts/check.sh commit`: exit 0.
- `tcg fragarach setup` (`fragarach/bootstrap.sh`, with HLS), then `bin/build-grammar` and `bin/build-passes`: exit 0.
- `tcg fragarach measure` (`fragarach/run.sh`): the first run stopped at `== lexicon` with exit 1, because the
  `default_cards` bulk file was not cached; after `python3 -I scripts/corpus.py`, exit 0. Results in
  `target/fragarach/results/` equal the 3c column of `2026-12-14-fragarach-rewire.md`: work 4,640 of 5,133 same normal
  form (90.4%), dev 800 of 883 (90.6%); typed IR 27 of 27 laws, 3,872 dev cards read back, 0 not. It took about 21
  minutes (log times), against the 11 of the usage text; not yet timed on a quiet machine.

## What changed

| Piece | Change |
|---|---|
| Hook (`.claude/hooks/better-tools.py`) | `.hs` is code (`rg` refused over `fragarach/src`, `app`, `test`, `harness`, `tracker`, `-t haskell`); `.gf` and `.cabal` are source files (Read and Edit) but text to `rg`. Selftest 108 of 108 |
| Language server | a second local plugin, `fragarach-hls@tcg-local` (`fragarach/bin/hls --lsp`), enabled in `.claude/settings.json`; HLS type-checks a module in about 20 s cold |
| `code-search` skill, `CLAUDE.md` | Haskell through the LSP tool and `ast-grep -l haskell` (patterns checked), the grammar through `rg` |
| `scripts/code-map.py` | a `fragarach` section: Haskell modules (`-- \|` doc, types, top-level signatures), harness Python, grammar; the Rust part unchanged byte for byte |
| `scripts/file-sizes.py` | covers fragarach's `.hs`, `.py`, `.gf`; none is over 1,200 lines (largest: `grammar/OracleEng.gf`, 1,043) |
| Gate (`scripts/check.sh commit`) | step "fragarach (grammar, passes, laws)": `bin/build-grammar`, `bin/build-passes`, the new `bin/laws`; 5.4 s warm (`time`), limit 900 s for a first build; without `.toolchain/` it prints `⚠ … SKIPPED` |
| New machine (`tools.machine`) | the toolchain as optional; the bulk files `measure` needs; `bootstrap.sh` now checks for both bulk files |
| `tcg fragarach` usage | output paths under `target/fragarach/`; measure's time and its bulk-file need |
| `.gitignore` | `fragarach/dist-newstyle/` (cabal writes a config cache there despite `--builddir`) |

The gate step is the owner's interim choice (2026-12-18): the agreement ratchet (`verification.agreement`) needs the
judged list of step 7, and its four open decisions are asked then.

## Not done here

`duckdb` is still in `fragarach/uv.lock`: it goes with `tcg query` (step 4). `bin/*`, `run.sh` and `bootstrap.sh` are
still separate scripts behind `tcg fragarach` (`fragarach.entry`); `bin/laws` follows their pattern.
