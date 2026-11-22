# Rewrite manifest

Status: **approved** by the project owner (2026-11-17) (K0 deliverable 4 of
`docs/architectures/v0.5.md` §9.1). Once approved, implementing agents read it and never add,
remove or move entries (§9.2 rule 1).

Every tracked file matches **exactly one** pattern below. Patterns are git pathspecs relative to
the repository root. Coverage was checked by script against `git ls-files` on branch `rewrite` when
K0 was completed: 500 files (code, data and the K0 documents), each matching exactly one
pattern; re-check before approval.

## REWRITE

Every code file and every file that describes how to work on the code. **All of them are deleted
at the start of K1**, right after tagging `v0.3-final`, and written again from v0.5 and
`docs/architectures/ir-v2.md`. Old files may be read at the tag for test cases and edge cases;
nothing is copied (§9.2 rule 3).

| Pattern | Files | Rewritten in | As |
|---|---|---|---|
| `Cargo.toml`, `Cargo.lock` | 2 | K1 | the new workspace |
| `.cargo/config.toml` | 1 | K1 | `cargo cr` alias to the rewritten CR tool |
| `.github/workflows/**` | 1 | K1 | CI over the new crates, incl. `cr check` |
| `.claude/skills/**` | 1 | K1 (`cr-lookup`, with the CR tool), then with each component | skills for the new design only |
| `crates/**` | 49 | K1–K6, per v0.5 §9.1 REWRITE table | the new crates; the CR tool first |
| `scripts/**` | 3 | as needed | |
| `cards/prelude.card` | 1 | K2 | the IR v2 prelude |
| `cards/mvp.card`, `cards/probe.card`, `cards/gated.card` | 3 | K1–K2 | test cards for milestone exit criteria |
| `cards/oracle/**` | 82 | K6 | re-converted from Oracle text with double conversion (v0.5 §7) |

## KEEP

Data and documents. **Not deleted at K1; changed only through their own tool (`cr annotate`, the
Scryfall import) or by a person, never edited by hand by an implementing agent** (definition
approved 2026-11-17; v0.5 §9.1 allows no fourth class).

| Pattern | Files | What |
|---|---|---|
| `docs/cr/cr.txt` | 1 | the rules baseline |
| `docs/cr/annotations.json` | 1 | rule notes; statuses reset to `needed` and `code` links dropped at K1 by the rewritten CR tool (v0.5 §9.1) |
| `cards/raw/**` | 272 | Oracle text keyed by Oracle ID (234 M12 + 38 imported for the stress catalog) |
| `cards/rulings/**` | 63 | Scryfall rulings of the stress-catalog cards, keyed like `cards/raw/` |
| `cards/sets/**` | 3 | set lists: `m12.tsv`, `m12.md`, `stress.tsv` (catalog entry → Oracle ID) |
| `docs/architectures/**` | 5 | v0.4 and v0.4rev2 (superseded), v0.5, `ir-v2.md`, `test-vectors.md` |
| `docs/adr/**` | 6 | design history, `stress-catalog.md` and this manifest |
| `docs/archive/card-authoring.md` | 1 | v0.3 card language, history (marked superseded) |
| `SPEC.md` | 1 | SPEC v0.3: folded into v0.5 Appendix B and removed (2026-11-17) |
| `.gitignore`, `rustfmt.toml` | 2 | project configuration |

## DELETE

| Item | Why |
|---|---|
| `docs/STATUS.md` | status of the v0.3 engine; marked superseded |
| `docs/cr/coverage.md` | generated from v0.3 tests; replaced by `cr status --tests` |
| branch `wip/wave3b-partial` | superseded (not a file) |

## Not files: preserved elsewhere

| Item | Where it lives now |
|---|---|
| Test vectors (PRNG) | `docs/architectures/test-vectors.md` (KEEP) |
| CR pitfalls learned in v0.3 | `docs/cr/annotations.json` (115.5, 510.1c, 702.19b, 734.1) |
| Testing and tooling lessons | the agent memory note "engineering lessons" |

## Approval

- [X] Coverage re-checked: every `git ls-files` entry matches exactly one pattern.
- [X] KEEP class contains no code and nothing that describes how to work on the code.
- [X] Approved by: Davide  date: 2026-11-17
