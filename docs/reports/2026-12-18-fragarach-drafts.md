# fragarach into the pipeline (merge step 3.6) and the split retired, 2026-12-18

The owner's decisions of 2026-12-18 are in `docs/MASTER_PLAN.md` (step 6): measure first (step 8, done the same day:
`2026-12-18-fragarach-final-heldout.md`), the draft as comments in the `.card`, `drafted-by` as the record's 14th
column, refusals mapped in `fragarach/gap-map.tsv`; then, after step 8, every card on the work side, the map's
`fragarach` and `mixed` values, plain English in the `;=` lines, and the registry rows the map found wrong fixed now.

## What was built

- **The record** (`crates/tcg-cli/src/verify.rs`): a 14th column `drafted`, `-` or `fragarach@<commit> <tier>`;
  files of 13 columns still read; `tcg verify record --drafted`. Two tests.
- **The backend** (`fragarach/src/Engine.hs`, `app/Convert.hs`): `convertTagged`, and `convert --tags`, which prints
  where each written form sits in the card and which Oracle abilities it came from. Plain `convert` is unchanged:
  byte-identical on all 21,854 work cards of the pinned run, and `--tags` adds only its `;@` lines (a scratch script
  over `build/engine/work/*.card` and `work.tsv`).
- **`tcg fragarach draft OID...`** (`bin/draft`, `harness/draft.py`): the draft in the card's comments, its tier, and
  `drafts/index.tsv`; `lost.py`'s `meaning` is now importable for it.
- **`scripts/batch-packets.py`**: fragarach's draft as the packet of a card it drafts; for a card it refuses, the
  template draft with fragarach's reasons and gap rows; a loud line when there is no toolchain or build.
  `scripts/batch-check.py` refuses a leftover `;; drafted-by` or `;=` line.
- **`fragarach/gap-map.tsv`**: 120 rows. A subagent judged the 114 backend reasons met by refused work cards of the top
  7,500 (172 cards), reading each card and checking its sentence against our cards (`tcg-lsp --nearest`,
  `workspaceSymbol`): 75 `fragarach`, 33 an existing row, 6 `mixed`, none new. Six core reasons (not parsed,
  references, frames, rejected by the engine) are `fragarach`. Reasons met only below the top 7,500 have no row yet;
  `draft` prints them.
- **The registry** (`cards/gaps.tsv`, then `gaps.py sync`): `prose/ability-resolutions-this-turn` is built (the
  construct is `(times-resolved-this-turn)`, Scythecat Cub; Elrond's other sentence is `(the-ring-tempts-you)`);
  `prose/remove-counters-of-any-kind` covers Thrull Parasite's "remove a counter" in its description, and its rule is
  122.1 (it said 122.8, which is about moving counters; `cargo cr show 122.8`); Smoke joins `prose/untap-step-limit`,
  Wedding Announcement `prose/distinct-attackers-this-turn`, Retribution of the Ancients `cost/remove-x-counters` and
  `cost/remove-counters-of-kind-from-among`. Ashling the Pilgrim, freed with the built row, has a sentence ("remove all
  +1/+1 counters …, and it deals that much damage") with only near matches: its converter judges it.
- **The split retired** (`fragarach.measure.split`): every card is work; `prepare.py`, `measure.py`, `convert.py`,
  `gates.py`, `bin/gates`, `run.sh`, `census.py` have one side; the lexicon reads every card's text; `common.side` is gone;
  `split.json` is marked `retired`.

## Numbers

`tcg fragarach measure` on our corpus, every card work, the lexicon from every card's text (exit 1 at the generator's
`say gen`: "thread blocked indefinitely in an MVar operation"; that step alone then passed in 314 s, and the steps after
it were run by hand from `run.sh`'s lines; a race in `say`'s parallel saying, untouched here, left open):

| | |
|---|---|
| in-scope sentences parsed / round trip (`measure_work.json`) | 87.7% / 84.3% of 38,730 (work and dev on the pinned run with the work-only lexicon: 87.6% / 84.2%) |
| cards fully round-tripped | 14,278 of 32,139 (44.4%) |
| laws, read back | 27 of 27; 32,139 cards read back, 0 not |
| cards converted / accepted by `tcg check` (`convert_work.tsv`) | 17,131 / 16,817 |
| cards we have: the same normal form as ours | 6,833 of 7,541 (906 per mille) |
| **cards we lack with an accepted draft** | **9,272 of 19,154 with text** (before the retirement, work cards only: about 6,370) |

By play rank (cards we lack; a script over `build/engine/work.tsv` and `cards/oracle`): top 5,000, 469 lacked, 13
accepted, 10 rejected by `tcg check`, 76 refused, 365 not compiled; top 7,500, 1,341 lacked, 268 accepted, 20 rejected,
250 refused, 793 not compiled.

`tcg fragarach draft` on the 1,331 top-7,500 cards we lack with text took 15 s: **211 clean, 57 flagged, 1,063
refused**. Of the flagged drafts (a script over the draft files), 49 are flagged for other words said back, 9 for an
ability nothing is said back for, 2 for a second reading; **27 are flagged only because "each" (or "all", "every")
came back as a plural** ("each other creature you control" said as "other creatures you control"), a difference
`lost.meaning` counts and the rules don't: a tuning question for the owner. 33 refusal reasons of these cards have no
row in `gap-map.tsv` (2 to 6 cards each: reasons met by former dev and held-out cards, and core reasons such as
"a target for each", "modes without a head"); `draft` prints them, and the next judgement round maps them.

## Not done

- The fallback and guess markers (`fragarach.tiers`): no backend case guesses today; the audit is open.
- The agreement ratchet and the judged list (step 7), the blind scenarios and three-way comparison, the skill rewrite.
- A draft's `drafted-by` carries `+` when fragarach's sources differ from its last commit; `tcg verify` refuses it, so a
  card is recorded only from a committed compiler.
