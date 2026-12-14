# fragarach merge, step 3: inputs rewired (2026-12-14)

Plan: `docs/MASTER_PLAN.md`, "The architecture and the authoring pipeline", step 3.3. Design: `fragarach.measure.split`,
`fragarach.text`, `fragarach.grammar.parse`.

## What changed

- **Input.** fragarach reads cards through `scripts/corpus.py` (`SCOPE`, `in_scope`) from the cached bulk file
  (`scripts/scryfall_bulk.py`, `cached_path`; no download during a run). `FRAGARACH_INPUT=pinned` selects the pinned
  bulk file `fragarach/inputs/oracle_cards-20261130220158.jsonl.gz`, checked by its sha256 in `fragarach/split.json`.
- **Split.** Computed from the two salts in `fragarach/split.json` (`side()` in `harness/common.py`); the old table
  (`inputs/split.tsv`), its manifest and `harness/split.py` are removed.
- **Outputs.** `target/fragarach/build` and `target/fragarach/results`; the toolchain in `.toolchain/`.
- **Lexicon from work only** (3c). Keyword classes, counter kinds, plurals and keyword shapes were read from work and
  dev text; now from work text only (`harness/lexicon.py`, `harness/gf_lexicon.py`). Dev is seen as numbers only.
- **Ambiguity outcome** (3c). `measure.analyse` also returns the other trees that render the input; `measure_*.json`
  counts them in every rate group (`ambiguous`, `ambiguous_share_of_round_trip`); the work side writes
  `build/ambiguous_work.tsv`. Flagging the draft with the readings is step 6.

## 3a: identical on the pinned input

`FRAGARACH_INPUT=pinned tcg fragarach measure` (15 min), hashed with the step-1 script and compared with
`target/fragarach-baseline/hashes.tsv`: 11,807 files in both, 11,795 byte-identical; the 11 others identical after
removing parse times, absolute paths and the engine commit line (the same 11 as step 2); `parsed_now_train.txt` lists
what the run parsed, all of it from an empty build (the baseline's run had a full cache). The 15 files only in the
baseline are leftovers of older runs in the old repository, as in step 2. The computed split equals the old table on
all 32,495 cards: work 22,113, dev 3,913, held-out 6,469. Commit 94436329.

## 3b: our corpus

`tcg fragarach measure` on `oracle_cards` of 2026-12-12, compared with 3a (`frag-moved.py`, per side the cards and every
number in `results/`):

| Side | Pinned | Corpus |
|---|---|---|
| work | 22,113 | 22,120 (+7) |
| dev | 3,913 | 3,914 (+1) |
| held-out | 6,469 | 6,470 (+1) |

Nine new cards, none removed, none with changed text or units. The seven work cards are from one new set (Baron Vladimir
Harkonnen, Mohiam, Muad'Dib, Shaddam IV, Paul Atreides, Princess Irulan, Shai-Hulud). Every number that moved, moved by
them (work: cards with a full IR 15,285 to 15,289, converted 11,734 to 11,737), except the circle measure, whose sample
of abilities depends on the set of cards.

## 3c: work-only lexicon and the ambiguity outcome

Compared with 3b. The lexicon lost what only dev text attested: 15 counter kinds (carrion, chorus, contested, death,
egg, ember, eyeball, flame, mire, palliation, petal, promotion, sleight, story, takeover), the keywords demonstrate,
gravestorm and ripple, the action forage, and shapes that had three sightings only with dev's.

| | 3b | 3c |
|---|---|---|
| work: sentences parsed | 32,690 | 32,684 |
| work: cards converted | 11,737 | 11,730 |
| work: same normal form as our card | 4,644 of 5,137 | 4,640 of 5,133 (90.4%) |
| dev: sentences parsed | 5,719 | 5,641 |
| dev: cards converted | 2,020 | 1,994 |
| dev: same normal form as our card | 811 of 895 | 800 of 883 (90.6%) |

Dev lost 1.4% of its parsed sentences and 1.3% of its conversions, work almost nothing: that is the leak the change
closes (dev's own words were in the grammar). The agreement rate is unchanged on both sides.

Ambiguity (`measure_*.json`, `every_sentence.ambiguous`, units): work 64 of 30,793 round-tripping sentences, dev 14 of
5,352. Distinct work texts: 22 (`build/ambiguous_work.tsv`); the most used are "draw a card at the beginning of the next
turn's upkeep" (26 uses) and "any player may activate this ability" (18, an idiom and its composition: same meaning).
Some are real: "Auras attached to permanents you control have umbra armor" reads "you control" on the Auras or on the
permanents. The step-6 drafts flag them.

## Left for later steps

- A gate test pinning the split counts: with the gate step of step 5.
- The parse cache is invalidated by 3c's change of `analyse` (its source is part of the cache key): expected.
