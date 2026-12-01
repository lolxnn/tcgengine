# Step 4: the per-card verification record, proposal (2026-12-02)

Master plan, phase 1, step 4. Drafted by an agent (measurement scripts in the session scratchpad
`step4/`), for the owner's approval. Blind files on record rescued first: `bdfd6076` (63 folders, 659
files; with step 3's 719 files, 1,378 committed blind files).

## 1. Format and location
- `cards/verify/`, **one TSV per check run** (`2026-12-02-blind-edhrec-101.tsv`), header line and `#`
  provenance comments; append-only, never edited; a correction is a newer row; the latest row per
  (card, check, ref) wins. New files never conflict in git (alternative: one file with `merge=union`).
- Columns: `card` (file stem `name--oracle-id`), `date`, `commit` (HEAD, `+` if dirty), `kernel` (last
  commit touching `crates/tcg-kernel`), `lang`, `hash` (16 hex), `check`, `result`, `class`, `tokens`
  (integer, `~N` estimate, `-`), `batch`, and proposed `ref` (the evidence: blind file, scenario, XMage
  test, report) and `note`.
- Results: gate `pass|refused`; blind `equal` (normal form), `equivalent`, `wrong` (the first conversion),
  `second-wrong`, `both-wrong`, `differs` (not judged), `blind-refused`, `not-written`; scenario
  `pass|fail`; xmage `pass|fail|error|known|disputed|ambiguous`; audit `right|wrong`.
- **Gate rows only when a card's hash changes**; the gate checks every card's current hash has one.
- Size: backfill ≈ 13,800 rows (2–4 MB); a 100-card batch ≈ 160 rows.

## 2. Stable serialization and hashes
- The existing `impl Canon for CardDef` (`crates/tcg-ir/src/lib.rs` 365–440) encodes abilities through
  `Debug` text, skips mana cost `phyrexian`/`colorless` and the prototype/bestow/prepare faces, and writes
  `x` untagged (a collision gap in the card-database hash).
- New `tcg_ir::stable`: `Canon` for every IR type (29 enums, 508 variants, 11 structs), variants tagged by
  name, later-added fields written only when not default. By hand or by a derive (new proc-macro crate).
- Card hash: the whole normal-form `CardDef` (faces, halves, adventure, prototype, bestow, prepare, the
  tokens and emblems it creates), plus the normal form of each prelude keyword definition it names
  (keywords are identity in the IR, `prog.rs` 1274–1277). Kernel-implemented keywords fall under
  staleness.
- Corpus version: the prelude's macros as parsed trees, the keywords' compiled abilities, and
  `SIGNATURES` as parsed shapes (doc rewording changes nothing). `tcg fmt` changes neither hash (checked
  on 129 formatted blind files). `tcg ir --normal` over the corpus: 0.47 s.

## 3. Staleness
No precise form → kernel mapping exists. Measured over the history: per kernel file, the median kernel
commit marks 100% of cards stale (184 of 290 commits touch a file naming no IR variant); per function,
99% (last 60 commits); per match arm, 97% (10 of 60 commits touch under 10% of the corpus).
Proposal: a row is **stale when the card's hash changed** (exact); mechanical checks (gate, scenario,
XMage) rerun every gate and write a row only when a result or hash changes; judgement rows (blind,
audit) show **kernel-touched** (kernel commits since the row touching an arm or function that names a
form the card uses) as a re-audit ranking, not a verdict. Misses: helpers naming no variant (about half of
all commits), indirect paths. Every row keeps its kernel commit, so a better mapping can come later.

## 4. Error classes (13 + `other`)
1 `kernel` (the engine is wrong); 2 `compiler` (meaning changed silently); 3 `runner`; 4 `test` (the
scenario or outside test is wrong); 5 `approximation` (written knowing it inexact); 6 `data` (name, cost,
types, P/T); 7 `identity` (object followed wrongly across a zone change, 400.7, 608.2h); 8 `condition`
("if you do"/"when you do"/"this way" not tied, 603.12); 9 `sequence` (one at a time vs at once, "then",
101.4, 608.2c); 10 `choice` (who chooses, optional or not, how many, a hidden search that may fail,
701.23b); 11 `n-player` (right only with two players, 802.2a); 12 `scope` (set too wide or narrow:
owned vs controlled, 701.21a); 13 `value` (amount wrong or computed at the wrong time, 608.2h, 107.1b);
14 `form-meaning` (a form used for a meaning it doesn't have). `other` needs a note and becomes a class
proposal at the next checkpoint. A reviewer asks what had to change to fix it: card right → 1–4; card
wrong → 5, 6, then the first match among 7–14. One class per row; two errors, two rows. Past examples
for each are in the census reviews c1–c6 and the 2026-11-24 reports.

## 5. Backfill
Gate: 9,341 rows at HEAD (no past hashes recoverable). Blind: ≈1,366 pairs from the 1,378 committed files;
`equal`/`differs`/`refused` automatic, verdicts from census reviews c1–c6, r1–r3, m1, g2, g3, t1, the
2026-11-24 blind and risk reports, and the archived roadmap's per-batch notes. Scenarios: 1,447 cards
(2,613 tests in 56 files). XMage: 1,112 cards (1,438 passing tests) plus the known and disputed lists.
Audit: ≈500 rows (`cards/probe/results.tsv`, step 1d and step 2 cards, census silent traps, the
2026-11-24 sanity check). Not recoverable: tokens per card (`~average` from batch totals), exact past
commits (approximated from dates), past hashes.

## 6. Tool
`tcg verify hash | record | gate --write|--check | scenarios | xmage | stale`;
`scripts/census-blind.py --compare --record`; a one-shot `scripts/verify-backfill.py`. The batch protocol
calls `record` after conversion and review, `--record` after the blind check, `scenarios` after the
scenarios; the gate enforces `gate --check`.

## Decided (owner, 2026-12-02): all 13 approved as recommended
Per-run files in `cards/verify/`; card = file stem; gate rows only on hash change with a gate check;
`ref` and `note` columns; the stable encoding by a derive (a new proc-macro crate), and the existing
`CardDef` Canon fixed; 64-bit hashes; the card hash includes the prelude keyword definitions it names;
signatures as parsed shapes; stale = hash changed, kernel-touched as a ranking; the 14 classes, and rows
for the second run's errors; the backfill approximations, marked; `target/batches/` committed; the
`tcg verify` names.

## Decisions for the owner (as proposed)
1. Per-run files in a folder, or one file with `merge=union`. 2. Card identified by file stem or oracle id.
3. Gate rows only on hash change, with the gate check. 4. The `ref` and `note` columns. 5. Stable encoding
by hand or by a derive; and whether to fix the existing `CardDef` Canon. 6. Hash width 64 or 128 bits.
7. The card hash includes the prelude keyword definitions it names. 8. Signatures hashed as parsed shapes.
9. Staleness: hash-changed exact plus kernel-touched ranking, or any kernel commit. 10. The 14 classes;
rows for the second run's errors too. 11. Backfill approximations. 12. Commit `target/batches/` (632 KB).
13. Command names.
