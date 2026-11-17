---
name: import-set
description: Import a Magic set (or any Scryfall search) into the repo as raw per-card descriptions keyed by Oracle ID, plus a set list and triage index, ready for conversion. Use when starting work on a new set or refreshing card data from Scryfall.
---

# Importing a set from Scryfall

Two steps, so the network is used once and everything after is reproducible:

```sh
cargo build --release -p tcg-cli
./target/release/tcg scryfall fetch "set:m12" --out data/scryfall/m12.json   # cache (gitignored)
./target/release/tcg scryfall extract data/scryfall/m12.json --out cards
```

`extract` writes:
- `cards/raw/<name-slug>--<oracle_id>.txt`: one per Oracle card, set-independent, so a reprint
  maps to the same file. It holds the Oracle text, cost, type line, P/T and a heuristic triage.
- `cards/sets/<set>.tsv`: `collector_number<TAB>oracle_id<TAB>name`, the set membership.
- `cards/sets/<set>.md`: a triage index linking to the raw files.

The triage is a hint (regex-level). `tcg check` and the engine's capability gate are the
authority. Track progress with `./target/release/tcg set-status cards/sets/<set>.tsv --missing`.

## Rules for the fetch

- The client identifies itself as `tcg-engine-scryfall/<version>`, sends `Accept`, and waits
  about 120 ms between pages (Scryfall's guidance). Never put the user's identity in requests.
- Cards are keyed by `oracle_id` (reversible cards: from the first face). Cards without one are
  skipped with a warning.

## After importing

1. Read the full card list once to plan engine work. Group needed mechanics into waves (see the
   `add-mechanic` skill). A Native one-off implementation is acceptable only for genuinely unique
   cards, a couple per set at most. Many one-offs means the language is missing a concept.
2. Convert expressible cards (`convert-card` skill).
3. Add a random-play coverage gate for the set, like `crates/tcg-harness/tests/m12.rs`.
