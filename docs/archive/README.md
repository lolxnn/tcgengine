# Archive: records, not guidance

Everything in this folder describes a past state of the project. Nothing here is an instruction.
Don't follow these documents, and don't update them. For how things are now, start from
`CLAUDE.md` at the repository root, `docs/MASTER_PLAN.md`, `docs/ROADMAP.md` and `docs/architecture/`.

Scripts and code comments still cite a few of these files as the place a design came from. That
is a citation of origin, not a pointer to current rules.

| File | What it was |
|---|---|
| `architectures/v0.4.md`, `v0.4rev2.md` | The two drafts of the architecture review, replaced by `v0.5.md`. |
| `v0.5-milestones.md` | The K0–K8 status blocks that opened v0.5 until 2026-11-22: the rewrite as it happened. |
| `card-authoring.md` | The authoring guide for the old v0.3 language. Most of its forms no longer compile. |
| `adr/architecture-review-wave3.md` | Findings on the v0.3 engine that led to the rewrite. |
| `adr/representation-and-execution-model.md` | The proposal that became v0.4, then v0.5. |
| `adr/opinions/claude.md` | A second opinion on the v0.4 draft (unfinished text; all of it was adopted). |
| `adr/prior-art.md` | Background reading on how Arena, Forge and XMage model rules. |
| `adr/rewrite-manifest.md` | The file-by-file scope of the K1 rewrite. Carried out on 2026-11-17. |
| `plans/next-sets.md` | The K7 order of sets after Innistrad. Done. |
| `plans/k8-corpus-analysis.md` | The K8 plan: corpus tools, the gap registry, the probe. Done. The scripts it specified cite it. |
| `plans/k9-all-cards.md` | The K9 strategy draft. Its direction holds; its method was replaced (see `docs/ROADMAP.md`). |
| `k8-conclusions.md`, `k9-briefing.md` | What K8 found, and the briefing written for outside reviewers of K9. |
| `opinions/corpus-strategy.md`, `corpus-strategy-fable.md`, `k9-fable.md` | Opinions and outside reviews of the K8 and K9 plans. |
| `opinions/engine-and-calibration.md` | The 2026-11-21 opinion on silently wrong cards, with the review that led to the XMage oracle and the path audit. |
| `reports/` | Dated reports of unattended runs: M1, 2026-11-21 overnight, the path audit, the first XMage results, the 2026-12-01 implementation facts. |
| `architectures/` (`v0.5`, `ir-v2`, `web`, `multiplayer`, `commander`, `granting-abilities`, `stress-catalog`, `test-vectors`) | The design documents until 2026-12-14, replaced by `docs/architecture/`. Tests still cite stress-catalog and test-vector entries by id. |
| `opinions/`, `analysis/`, `corpus/effects.md` | Opinions, reviews and analyses up to 2026-12-14, the fragarach merge plan among them. |
| `fragarach/` | fragarach's own documents at `65e3bd0` (its README, `CLAUDE.md`, `GENESIS.md`, `docs/`, its CI workflow), from when it was a separate repository; its design is now `docs/architecture/fragarach/`. |

The standing guidance these documents contained was moved to `docs/ROADMAP.md` (principles and
open decisions) before they were archived.
