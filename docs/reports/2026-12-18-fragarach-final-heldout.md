# fragarach: the final held-out measurement (merge step 3.8), 2026-12-18

The owner's decision D4 (`authoring.designed.trial`): one final measurement of the held-out side, on the pinned input,
then the blind split is retired. Taken before step 3.6 by the owner's decision of 2026-12-18 ("measure first"), so that
drafts may cover every card.

## Command

    FRAGARACH_INPUT=pinned timeout 3600 bash fragarach/run.sh --final

On master at f12dcad6 (grammar sha256 `2ca043ef…2008f`), input `fragarach/inputs/oracle_cards-20261130220158.jsonl.gz`
(sha256 checked against `split.json`). Exit 0. The held-out side was parsed in 60 s; it printed numbers only
(`measure.py heldout`), written to `target/fragarach/results/measure_heldout.json`.

## Results

Sentences, from `measure_{train,work,dev,heldout}.json` (in scope: sentences without a back reference to another
ability; a script over those files, numbers only):

| Side | Sentences | Parsed | Round trip | In scope | Parsed | Round trip | Ambiguous | Cards fully round-tripped |
|---|---|---|---|---|---|---|---|---|
| work | 39,879 | 81.9% | 77.2% | 26,346 | 87.8% | 84.4% | 52 | 9,690 / 21,854 (44.3%) |
| dev | 7,055 | 79.9% | 75.8% | 4,697 | 86.3% | 83.3% | 14 | 1,699 / 3,871 (43.9%) |
| **held-out** | 11,622 | 79.8% | 75.4% | 7,671 | **86.1%** | **83.0%** | 22 | 2,846 / 6,405 (44.4%) |

Held-out in-scope sentences by novelty against the training side:

| | Sentences | Parsed | Round trip |
|---|---|---|---|
| same text as a training sentence | 3,790 | 95.9% | 95.3% |
| same pattern | 1,209 | 93.9% | 90.2% |
| pattern not in training | 2,672 | 68.5% | 62.2% |

Cards to our language (`convert_{work,dev}.tsv`; held-out cards are never converted): work 11,727 converted, 11,521
accepted by `tcg check`, 4,640 of 5,133 the same normal form as our card (904 per mille); dev 1,994 converted, 1,955
accepted, 800 of 883 the same (906 per mille).

## Reading

- Held-out is within half a point of dev on every share (0.2 and 0.3 on in-scope parsing and round trip), and 1.7 points
  below work on in-scope parsing: the grammar did not
  fit its training text much more than the text it never saw. Dev, read as numbers only, was an honest stand-in.
- What a new sentence costs: a sentence whose pattern is new parses 68.5% of the time against 95.9% for a known text. The
  gap between a corpus and a new set is mostly new patterns, which is what grammar work after the split adds.
- Ambiguity stays rare: 22 of 6,364 round-tripped held-out sentences (0.35%), never more than two readings.

## After

The split is retired (D4): `fragarach.measure.split` and step 3.8 of `docs/MASTER_PLAN.md`. From now on fragarach is
measured by what the pipeline finds wrong in its drafts, batch by batch (`authoring.designed.trust`). The pinned run
rewrote `fragarach/generated/keyword_shapes.json` from the pinned input; it was restored to the committed version (our
corpus), and the build under `target/fragarach/` is rerun on our corpus before drafting.
