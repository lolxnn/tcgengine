# Step 5: the baseline audit (2026-12-02)

Master plan step 5: 100 playable cards that no blind check and no scenario had looked at, each converted
again blind and given scenarios written from its Oracle text, rulings and the rules only. The report, with
the verdicts and the rate: `docs/reports/2026-12-02-step-5-baseline.md`.

- `sample.txt`: the 100 stems. Drawn by `scripts/sample-unchecked.py` with **seed 20261202** from 6,869
  cards (a gate `pass` row, no `blind` or `scenario` row in `cards/verify/` at commit 4e35ac7c).
  Reproduce: `python3 -I scripts/sample-unchecked.py 20261202 100 OUT --at 4e35ac7c`.
- `blind/`: the 100 blind conversions (all playable). Compare them with the cards:
  `python3 -I scripts/census-blind.py --compare --list cards/census/step5/blind`.
  **Contaminated** (the converter's ast-grep search over `cards/oracle` showed it a line of the existing
  card): `crystalline-nautilus`, `blossoming-calm`, `nasty-end`. All three compare equal; leaving them out
  changes no verdict and not the rate.
- The scenarios (195, then 196 with the Spreading Flames zero-target test) moved into the gate:
  `cards/scenarios/step5-baseline-1.sx` … `-4.sx`.

Where the verdicts are, in the verification record (`cards/verify/`, batch `step5-baseline`):

| file | rows |
|---|---|
| `2026-12-02-blind-step5-baseline.tsv` | the comparison: 94 equal, 6 differs (Spreading Flames before its fix) |
| `2026-12-02-blind-step5-baseline-judged.tsv` | the 6 judged verdicts and the 3 contamination notes |
| `2026-12-02-blind-step5-baseline-judged-fix.tsv` | Spreading Flames after its fix: equal (read after the judged file) |
| `2026-12-02-scenario-step5-baseline.tsv` | the 196 scenario results |
| `2026-12-02-gate-2.tsv` | the gate row for Spreading Flames' new hash |
