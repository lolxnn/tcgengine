# The per-card verification record

Every check a card has been through, one row per card per check run (master plan step 4; the format and
the error classes: `docs/reports/2026-12-02-step-4-record-proposal.md`, decided by the owner 2026-12-02).
Nothing about verification lives only in an uncommitted folder or in prose.

- **One TSV per check run**, named `DATE-CHECK[-LABEL].tsv`: `#` lines saying where it comes from, the
  header line, the rows. **Append-only:** a file is never edited; a correction is a newer row, and the
  latest row per (card, check, ref) wins (files in order of their name without `.tsv`, so `DATE-CHECK` comes before `DATE-CHECK-2`
  and `DATE-CHECK-LABEL`; rows in file order).
- Written by `tcg verify` (it refuses an unknown check, result or class), and once by
  `scripts/verify-backfill.py` (2026-12-02, everything known before the record existed).

| column | |
|---|---|
| `card` | the card file's stem, `name--oracle-id` |
| `date` | YYYY-MM-DD |
| `commit` | HEAD when written (`+`: `cards/`, `cards/verify/` aside, or `crates/` had uncommitted changes) |
| `kernel` | the last commit touching `crates/tcg-kernel` then |
| `lang` | the corpus version (`tcg_lang::Prelude::version`: the prelude's definitions as parsed trees, the keywords' compiled abilities, the form signatures as parsed shapes) |
| `hash` | the card hash (`tcg_ir::stable::card_hash`: the normal form of the whole card and of the prelude keyword definitions it names), 16 hex digits; `?` not recoverable |
| `check` | `gate`, `blind`, `scenario`, `xmage`, `audit` |
| `result` | gate `pass` `refused`; blind `equal` (normal form) `equivalent` `wrong` (the first conversion) `second-wrong` `both-wrong` `differs` (not judged) `blind-refused` `not-written`; scenario `pass` `fail`; xmage `pass` `fail` `error` `known` `disputed` `ambiguous`; audit `right` `wrong` |
| `class` | for a wrong result: `kernel` `compiler` `runner` `test` (the card right, something else wrong); `approximation` `data`, then the first match among `identity` `condition` `sequence` `choice` `n-player` `scope` `value` `form-meaning` (the card wrong); `other` with a note (a class proposal at the next checkpoint). One class per row; two errors, two rows; rows for a second run's errors too |
| `tokens` | an integer, `~N` an estimate, `-` |
| `batch` | the conversion batch |
| `ref` | the evidence: blind file, scenario, XMage test, report |
| `note` | free text, `-` for none |
| `drafted` | on rows of a written card (`tcg verify record --drafted`), what drafted it: `fragarach@COMMIT TIER` (tier `clean`, `flagged` or `refused`), `-` for none or written by hand. Added 2026-12-18 (owner); files written before have 13 columns and their rows read as `-` |

**Gate rows only when a card's hash (or gate result) changes:** `scripts/check.sh commit` runs
`tcg verify gate --check`, which fails when a card's current hash has no gate row; `tcg verify gate --write`
adds them. Mechanical checks (`tcg verify scenarios`, `tcg verify xmage`) write a row only when a result
or a hash changed. **Stale** (`tcg verify stale`): a row whose card hash changed since; for blind and audit
rows, also the kernel commits since that changed lines naming a form the card uses ("kernel-touched", a
ranking for re-audit, not a verdict).

The batch protocol: `tcg verify record` after conversion and review, `scripts/census-blind.py --compare
--record --batch B --tokens ~N` after the blind check (then `tcg verify record --check blind --from TSV`
for the judged verdicts), `tcg verify scenarios --files PREFIX --batch B --tokens ~N` after the scenarios
(only the batch's own files, so the batch and tokens go on its rows only), `tcg verify gate --write`
before the commit. Step 5's run (`docs/reports/2026-12-02-step-5-baseline.md`) is an example.

**The blind draw and its workspace.** `python3 -I scripts/sample-unchecked.py SEED 15% SAMPLE --batch-cards
BATCH.txt` draws a batch's blind sample (`SEED N OUT [--at COMMIT]`: from the cards with no blind or
scenario row, as step 5 did). `python3 -I scripts/blind-workspace.py create NAME SAMPLE` makes a git worktree
(`target/blind/NAME`) where the sample's card files, the files under `cards/` naming them and their rows here
are gone, so no search can show a blind converter the card it converts (step 5's three leaks); `check NAME
SAMPLE` confirms it, `remove NAME` ends it. Blind agents work there, without the LSP tool (it indexes the
main checkout; `./target/release/tcg-lsp --nearest` in the worktree does), and write to the output folder it
prints (`cards/census/NAME/blind/` by default), which `scripts/census-blind.py --compare --record` reads.

**The backfill (2026-12-02)** marks what it couldn't recover: `?` hashes (a past hash), commits taken
from the date (the last commit of that day), `~` tokens (a batch's total over its cards).
