# From Oracle text to a committed card {#authoring}

Status: **Built** (part 1, by hand) and **Designed** (part 2, decided 2026-12-14), written 2026-12-14. Built: `scripts/`
(`next-batch.py`, `template-cards.py`, `batch-packets.py`, `batch-check.py`, `card-lint.py`, `gaps.py`,
`sample-unchecked.py`, `blind-workspace.py`, `census-blind.py`, `coverage-map.py`), `crates/tcg-cli/` (`tcg check`, `tcg fmt`,
`tcg ir`, `tcg verify`), `crates/tcg-lsp/`, `cards/scenarios/`, `cards/verify/`, `cards/gaps.tsv`. Designed: the owner's
decisions in `docs/archive/opinions/2026-12-14-fragarach-merge.md`.

How a card gets from its Oracle text (`cards/raw/`) to a file in `cards/oracle/` that the project trusts. The card
language and its forms are `language.*`; the files and their record are `cards.*`; how a draft is made by the compiler
from Oracle text is `fragarach.*`; the tests and the ratchets are `verification.*`. This file is the process that joins
them, and the reasons for each of its checks.

The one idea behind every step: **a card is data written by something that can be wrong, so the pipeline's job is to
make a wrong card show itself before the commit, and to measure how often it does not.** Nothing here makes a card
right by authority. A card that the language cannot say exactly is not written (`principles`).

| Part | Ids | What |
|---|---|---|
| Built: the pipeline today | `authoring.built.*` | Pick, draft, write, check, scenarios, blind check, gaps, close the batch |
| Designed: the pipeline decided 2026-12-14 | `authoring.designed.*` | fragarach drafts, tiers, review by tier, defences against anchoring, the agreement ratchet |

---

## Part 1: the pipeline today {#authoring.built}

Status: **Built**. Done by agents (a coordinator and converters, which are model sessions) following the skill
`.claude/skills/card-conversion/`. The skill is the working procedure and carries the lessons a conversion needs; this
file keeps the shape and the reasons, and does not copy its form-by-form advice (`docs/language-reference.md` is
the reference, `language.tools.reference`).

### The stages {#authoring.built.stages}

Status: **Built**.

```
pick a batch -> import raw -> draft -> packets -> convert -> check -> XMage -> scenarios -> blind check -> judge
   -> register gaps -> record -> commit gate -> regenerate coverage, update the plan
```

| Stage | Who | Tool | Output |
|---|---|---|---|
| Pick | coordinator | `scripts/next-batch.py` | `cards/sets/NAME.tsv`, a list of oracle ids by play rank |
| Import | coordinator | `scripts/scryfall-import.py` | `cards/raw/<slug>--<oracle_id>.txt` (and `cards/rulings/`) |
| Draft | coordinator | `scripts/template-cards.py --draft` | `target/drafts/<stem>.card` |
| Packet | coordinator | `scripts/batch-packets.py` | `target/packets/NAME/<stem>.card`: draft, rulings, nearest cards |
| Convert | converter agents (40-50 cards each) | Read, Write | `cards/oracle/<stem>.card`, or a report line |
| Check | converter, coordinator | `scripts/batch-check.py`, `tcg check` | `ok` or the reasons |
| XMage | coordinator | `tcg xmage` | tests that name the batch's cards, judged by the rules |
| Scenarios | a second agent that does not read the cards | `tcg xmage --file` | `cards/scenarios/<batch>.sx` |
| Blind check | a third agent, without the cards | `blind-workspace.py`, `census-blind.py` | normal-form comparison, judged |
| Gaps | coordinator | `scripts/gaps.py register` | rows of `cards/gaps.tsv` |
| Record | coordinator | `tcg verify` | rows of `cards/verify/` |

A batch is about 100 cards by play rank (Scryfall's `edhrec_rank`), or the cards a gap round unlocked plus any other
gap-free cards (`docs/MASTER_PLAN.md`, "Batch protocol"). `next-batch.py` skips what is played, quarantined, or known
blocked (by a certain gap, a `blocked` entry, or a clean prose pattern of `cards/gaps.tsv`): there is no point in
attempting a card whose gap is already known.

### The converter's input {#authoring.built.packet}

Status: **Built**: `scripts/template-cards.py`, `scripts/batch-packets.py`, `crates/tcg-lsp/` (`--nearest`).

A converter does not research. It gets a **packet**: the card's fields, each ability's Oracle text, and under it either
code or `; TODO: write this ability`. Under a TODO, the code of the two or three converted cards that say that text or
the nearest (the language server's sentence search, `language.tools.lsp`), and the reference entry of each form that
code uses. The card's rulings sit at the top as `;|` lines.

The draft fills a line only when it is known: a keyword in the tables, a text two converted cards or more say the same
way, or from a shape's template (three cards or more, all given back by it). Never from one example, never a text
linked to another ability (607). A card of another layout (double-faced, split, Saga, Class) is not drafted; its packet
has the raw file and a TODO under each line.

Why a packet and not a search budget: batch 1's converters spent about 8k tokens a card and often hundreds of commands
on lookups the coordinator can do once for all. Giving the nearest cards up front keeps the work to about 3-5 tool calls
a card and makes the converter compose from what exists (`language.prelude.composition`) rather than invent.

The cost: a drafted line is read by a converter who was handed it, which is exactly the setting where a reviewer
approves what looks plausible. The skill says to read drafted lines "against the card's own text and rulings like any
other"; the blind check below exists because that is not enough alone. `authoring.designed.anchoring` is the same
problem at a larger scale.

### Writing and checking one card {#authoring.built.check}

Status: **Built**: `crates/tcg-cli/src/main.rs` (`tcg check`, `tcg fmt`), `scripts/card-lint.py`,
`scripts/batch-check.py`.

A converter writes `cards/oracle/<stem>.card`: every TODO written, every `;|` line deleted, never a card approximated.
Then, over the whole share, `python3 -I scripts/batch-check.py FILE…`, which runs and reports in one line per card:

| Check | Catches |
|---|---|
| `tcg check` | a compile error (with its line); the oracle id or a printed field (cost, types, P/T, loyalty) that disagrees with the raw file; the capability gap that makes a card not `playable` |
| the compiler's own checks (`language.compiler.checks`) | unread bindings, shape errors with "did you mean", signatures, unset X |
| `card-lint.py` | mistakes that compile: each rule is a class of wrong card a review once found (`delayed-new-object`, `one-at-a-time`, `forced-find`, ...). A finding is fixed, or excused on the card with `; lint: RULE reason` |
| a TODO or `;|` left | a card that would compile as a smaller card |
| `tcg fmt` | rewrites the playable ones to the canonical layout (the gate checks it) |

A converter that doubts a card says so (`DOUBTS`); the second pass reviews every doubted card, since the batches
showed that more than half of them were wrong. A card that needs research beyond its packet goes on a `HARD` list,
unwritten, for a second pass with the full workflow of the skill (a stronger model).

The conversion stage never edits the language: not `cards/prelude.card`, not Rust, not `cards/gaps.tsv`, not another
agent's files. Several agents work at once, and a language change in the middle of a batch would change what the others'
cards mean. Language changes come in a gap round, between batches (`authoring.built.gaps`).

### The checks from outside {#authoring.built.outside}

Status: **Built**.

The compiler and the lints can only refuse what they can see. Three checks look at the card from a place the author did
not see, because an author's own reading of the Oracle text is the one thing the file has already been shaped by.

- **XMage tests**, `tcg xmage`: a strong outside check, not the specification. A failing test is judged against the
  Comprehensive Rules and the rulings (`cargo cr`), and is one of: the card is wrong (fix it); the engine is wrong (a
  kernel bug); the runner mistranslated; XMage is wrong (disputed with the rule). Never bend a card to pass a test.
  The ratchet in the commit gate (`verification.*`) keeps a passing test passing. Per-card lookups are not part of a
  converter's work; the coordinator runs the batch once.
- **Scenarios**, `cards/scenarios/<batch>.sx`: small scripted games with exact results, written by an agent that sees the
  Oracle text, the rulings and the rules and **not** the `.card` files; each expectation is derived before the scenario
  is run (format and how a failure is judged: `cards/scenarios/README.md`, `verification.*`). The gate runs every file.
  A card whose scenario fails is wrong, or the scenario is: the rules decide.
- **The blind check**: about 15% of a batch's cards are converted again by an agent that cannot see them, and the two
  are compared through the IR's normal form (`tcg ir --normal`, `language.normal.*`: order-free lists sorted, bindings
  renumbered, so equal means the same). Each difference is judged by the rules: `equal`, `equivalent`, the first
  conversion `wrong`, the second `wrong`, or `both-wrong`.

How the blind check stays blind, and why it is built the way it is: the first baseline (step 5) leaked three times,
because a blind agent's searches over `cards/oracle` found the very cards it was meant not to see. So the draw
(`python3 -I scripts/sample-unchecked.py SEED 15% SAMPLE --batch-cards BATCH.txt`, from cards with no blind or scenario
row, by a seeded `random.Random`) is followed by a **git worktree without the sample**
(`scripts/blind-workspace.py create NAME SAMPLE`): the sample's card files, every file under `cards/` that names them,
and their record rows are deleted in that worktree, so no tool that reads files can show the card. The blind agent works
there, writes to a separate folder, and does not use the LSP tool (its server indexes the coordinator's checkout);
`tcg-lsp --nearest` run in the worktree answers "how is this said?" from the blind corpus. `blind-workspace.py check`
confirms the worktree is clean; `remove` ends it.

The blind agent writes from scratch and never from a draft: a line filled in by a draft in both conversions would
agree with itself, and a wrong draft would go unseen. This rule is the one the designed pipeline must keep
(`authoring.designed.anchoring`).

Each mistake found is searched for by its shape in the pool of played cards and, when a machine can see it, becomes a
`card-lint.py` rule, a compile-time refusal or a skill lesson: **a class gets a check, not more review**.

### Blocked cards and gaps {#authoring.built.gaps}

Status: **Built**: `scripts/gaps.py`, `cards/gaps.tsv`; the quarantine list is `docs/corpus/problematic-cards.md`.

A card the language cannot say exactly is not written. The converter reports one TSV line per (card, missing
construct): `CARD NAME, GAP_ID, CR RULES, THE ORACLE SENTENCE`, listing every missing piece of the card, not the first
found. `GAP_ID` is a row of `cards/gaps.tsv` (`gaps.py list`, `show ID`), or `NEW:kind/name` for a new gap named after the
rules concept. The coordinator registers the lines (`gaps.py register FILE`): each card's oracle id joins the row's
`blocked` column, a `NEW:` id becomes a row, and the rule numbers of a new row are checked with `cargo cr`.

Why register at all: without it, a blocked card exists only in a report and the ranking of what to build next
(`gaps.py rank`: open gaps by the cards each alone blocks) undercounts it. The cost class of a row (`prelude`, `ir-form`,
`kernel`, `card-model`) orders the work: a prelude definition costs nothing at runtime, new IR is code everywhere
(`language.prelude.composition`).

Whether a gap is worth building is counted, never guessed: a row's `cards` is the number of corpus cards whose text
matches its pattern. 10 or more is general (build the construct), 2 to 9 recurring, 1 a one-off (compose it or leave
it blocked). Dungeons, venture and the initiative are quarantined by the owner (`quarantine/dungeons`): never built, and
the rest of such a card is not written.

A **gap round** is the work between batches: group the open gaps, build the prelude definitions and general constructs
in the order above, convert the cards they unlock, and only then the next batch. Before a card is called blocked a
converter looks once more (batch 9's converters set aside eight cards that could be written): the form's reference
entry, then the compiler's string literal.

### Closing a batch {#authoring.built.close}

Status: **Built**: `scripts/check.sh commit`, `tcg verify`, `scripts/coverage-map.py`.

1. `python3 -I scripts/batch-check.py` over the whole batch; `tcg xmage` once.
2. Record, into `cards/verify/` (`cards.*`; the rows are append-only): `tcg verify record` after review, the blind
   comparison (`census-blind.py --compare --record`, then the judged verdicts), `tcg verify scenarios --files PREFIX --batch B`,
   then `tcg verify gate --write`. The record carries the batch and the tokens per card, which is how a batch's cost is
   compared with the last.
3. `scripts/check.sh commit` itself exits 0 (the gate: code map, language reference, lint, format, the record, clippy,
   the tests with random games over the whole pool, `cargo cr check`, the XMage ratchet, golden hashes, the bench). The
   exit code is read, not grepped. Only then commit and push.
4. After a batch or a new construct: `python3 -I scripts/coverage-map.py`, then the Status table of `docs/MASTER_PLAN.md`
   (and `docs/ROADMAP.md` when an item closed). The coverage numbers are generated and linked, never copied into
   documents (`README.md` of this folder, rule 6).

### The two measures {#authoring.built.measures}

Status: **Built** as policy: `docs/MASTER_PLAN.md`, "Two measures" (the owner, 2026-12-05).

| Measure | Counts | Consequence |
|---|---|---|
| **Escape rate** | a card found wrong after its batch's commit (a later review, an XMage test, a scenario, a blind sample of committed cards) | More than max(2 x baseline rate x cards committed, 3) since the last report stops conversion for the owner's call |
| **First-pass rate** | wrong cards the pipeline catches before commit | A signal. More than 3 per 100 pauses nothing; each class found gets a lint, a compile-time refusal or a lesson, and a sweep of the corpus for the same shape |

The baseline is 1% (Wilson 95% interval 0.2% to 5.4%), measured at step 5 on 100 unchecked cards. Why two: a mistake
caught before the commit is the pipeline working ("mistakes are happy incidents"), and punishing it would push
reviewers to hide doubt; a mistake that got through is the only measure of whether the pipeline can be trusted. The
older single stop rule counted both and is kept in the plan as a record.

The error classes are the record's (`cards.*`): the card right and something else wrong (`kernel`, `compiler`, `runner`,
`test`), or the card wrong (`approximation`, `data`, then `identity`, `condition`, `sequence`, `choice`, `n-player`,
`scope`, `value`, `form-meaning`).

### Which model does what {#authoring.built.models}

Status: **Built** as practice since batch 2 (2026-12-02): `docs/MASTER_PLAN.md`, "The lean pipeline".

Conversion from a packet, and the scenarios, run on the cheaper model; the `HARD` and `DOUBTS` second pass, the blind
check and the judging of differences run on the strongest one. Why: a packet turns conversion into composition of known
forms, while judging a difference between two conversions or deciding a rules question is where a weaker model fails
silently. Part 2 moves the line further (`authoring.designed.models`).

### Traps {#authoring.built.traps}

Status: **Built**.

- **A draft is not evidence.** A converted line a draft filled in is as likely to be wrong as the draft's source is, and
  its reader has been told it is right. Keep the blind check's rule: the second conversion never sees a draft.
- **A leak makes a blind check worthless and invisible.** Anything that reads the checkout (a search, the LSP tool, a
  census file naming a stem) can leak. Use the worktree, and run `blind-workspace.py check`.
- **`scripts/check.sh` is not edited while it runs** (a running script reads its own file).
- **Every run has a time limit** (`CLAUDE.md`): a conversion check or a scenario run that goes past a minute is stuck.
- **Do not register a gap by hand** into `gaps.tsv`: `gaps.py register` keeps the other rows and columns untouched.
- **Never `rg` or `grep` the card files**: the sentence search (`language.tools.lsp`) finds a sentence, with plurals,
  reminder text and filler removed, which a text search does not.

---

## Part 2: the pipeline decided 2026-12-14 {#authoring.designed}

Status: **Designed**: decided by the owner on 2026-12-14 (`docs/archive/opinions/2026-12-14-fragarach-merge.md`, "The authoring
pipeline" and "The merge"). Nothing in this part is built; the order of the work is in that document (steps 1-9). Card
conversion waits until it is.

What changes: the draft a converter starts from is no longer a template fill of lines other cards say, but a
**compilation of the Oracle text** by fragarach (`fragarach.*`: a grammar, a typed IR, a backend that writes cards in
this project's language). What does not change: the committed source is still the hand-written `.card` file, the checks
of part 1 still apply, and a card the language cannot say is still not written.

### The source stays hand-written {#authoring.designed.source}

Status: **Designed** (owner, 2026-12-14, decision 1).

`cards/oracle/*.card` remain the source, committed and reviewed. fragarach drafts them into `target/fragarach/drafts/`,
formatted by `tcg fmt`; agents review and correct; the reviewed file is copied to `cards/` as today. Cards are not
generated from Oracle text at commit time. Why: a generator's error would then be systematic and invisible, where a
reviewed file is a record that someone read it against the text; and the language and the generator can then change
independently, with the agreement ratchet below as the only coupling.

Independence: a difference between a draft and the Oracle text, or between fragarach and a committed card, is settled by
the Comprehensive Rules and the rulings, never by making one side copy the other. fragarach's core (grammar, references,
core language, IR) is never tuned on one card; its backend follows this project's conventions.

### Tiers {#authoring.designed.tiers}

Status: **Designed** (owner, 2026-12-14). What decides a tier is made by fragarach (`fragarach.*`); what each tier means
for review is here. The tier computation is **built** (2026-12-18, `fragarach.tiers`); the fallback and guess markers
are not.

| Tier | Meaning | Review |
|---|---|---|
| **clean** | accepted by `tcg check`; no backend fallback or marked guess; the English said back from the IR carries the same meaning-carrying words as the Oracle text | full at first (see below) |
| **flagged** | accepted, with a fallback, a guess or lost words | on the flagged sentences, and the rest as for clean |
| **refused** | a hole or a refusal | written by hand as in part 1, or a gap row |

Each draft comes with its tier, its IR, the IR said back in English beside the Oracle text (words that differ and carry
meaning marked), its holes with their sentences, and any fallback. A refusal maps to a row of `cards/gaps.tsv`, so the
gap registry and the ranking keep working (`authoring.built.gaps`).

### Trust by measurement {#authoring.designed.trust}

Status: **Designed** (owner, 2026-12-14, decision 4).

**Every draft is reviewed in full at first.** A tier (clean, flagged) moves to sampled review once **three consecutive
batches** have no escape in that tier (none found by the blind scenarios, the blind sample, the ratchet or the audit of
its cards); **one escape returns it to full review** (owner, 2026-12-14, slice-2 review). Why: fragarach's own agreement with committed cards is 90.4%
on cards we also have (measured by it, blind on dev: 90.6%), but agreement with a hand-written card is not correctness,
and the cards where it is wrong are the ones nobody has looked at. The only honest evidence that review can be relaxed is
the escape measure of `authoring.built.measures`, taken **per tier on the cards that tier served**, which the `drafted-by`
field makes possible.

### Against anchoring {#authoring.designed.anchoring}

Status: **Designed** (owner, 2026-12-14, decision 2).

A reviewer shown a plausible draft tends to approve it; the more often the draft is right, the stronger the habit. Two
defences, both measured per batch:

1. **Blind scenarios.** Scenarios written from the Oracle text and rulings **without seeing the draft** (as today, an
   agent that does not read the cards: `authoring.built.outside`), run against the reviewed card. A draft that was
   approved by habit meets expectations derived independently of it.
2. **A blind sample.** A model converts a sample of the batch without the draft (the blind check of part 1, which already
   never sees a draft), and its result is compared through the normal form with the reviewed card and with fragarach's
   draft. Three-way agreement is the strong case; a card where the reviewed card agrees with the draft but not with the
   blind conversion is the one to read first.

**No planted errors.** Reviewers are not tested with drafts seeded with known mistakes: it measures vigilance against a
trick rather than the quality of the card, and it spends review on invented work. The defences above measure the real
drafts.

### The agreement ratchet {#authoring.designed.ratchet}

Status: **Designed** (owner, 2026-12-14, decisions 3, D5). Where it runs and how it is skipped: `verification.*`.

In the commit gate (`scripts/check.sh commit`), fragarach's output for every committed card it accepts equals the card, or
the card is on a **judged list**: *equivalent* (same meaning, different notation), or *fragarach wrong*, with the reason
by the rules. Skipped without the toolchain, as the XMage ratchet is, and the skip is loud and its time measured.
Why: it turns every future change of the compiler or of a card into a check against the other, so that neither drifts
unnoticed; a difference not yet judged is a gate failure, which is a work item and not a mood.

Judging the first set of differences (about 490 cards, step 7 of the plan) is where old escapes are found. A difference
that is **our** card wrong is an escape: it is fixed and counts against the escape rule. A difference that is
fragarach wrong becomes a backend or core fix **by class**, never by card (`principles`).

### The `drafted-by` field {#authoring.designed.drafted-by}

Status: **Built** 2026-12-18 (owner's decision D6; the 14th column `drafted`, owner 2026-12-18): `verify.rs` (`COLUMNS`,
`TIERS`, `invalid`, `record --drafted`). The record's format is `cards.verify`; the tool is `tcg verify`.

A field on the verification rows of written cards: `fragarach@COMMIT` and the draft's tier, or empty. It is how the
error rate is measured per batch **on the cards fragarach served**, separately from the cards written by hand, and how a
tier earns relaxed review. It is also the reason the escape of a card can be traced to the version of the compiler that
drafted it, so a fix by class can sweep exactly the cards that version drafted.

### Escapes found by the audit {#authoring.designed.audit}

Status: **Designed** (owner, 2026-12-14, "adopted from the agent's critique").

Escapes found by the disagreement audit on cards already committed are fixed and **reported apart**, and do not pause
batches. Why: they come from a one-time sweep of the old corpus; counting them in the escape rate of the new pipeline
would stop work for a cause the new pipeline did not produce, and hiding them would hide that the baseline was optimistic.
They are written as `audit` rows (`wrong`, with the class) like any other.

### The trial batch {#authoring.designed.trial}

Status: **Designed** (owner, 2026-12-14; step 8 of the plan). A measurement, not a condition for the merge.

About 100 gap-free cards from the top 7,500 that fragarach accepts, full checks, compared with batch 10 and gap round 11
on tokens per card and wrong per 100, as batch 2 trialled the lean pipeline. Kept if it holds. What is measured is the
whole pipeline (draft quality, review, blind and scenarios), not fragarach alone; fragarach alone is measured by the
disagreement audit.

D4 of the decisions: after one final held-out measurement the blind split of fragarach is retired, and from then on it is
measured by what the pipeline finds wrong in its drafts, batch by batch.

### Gaps closed after each batch {#authoring.designed.gaps}

Status: **Designed** (owner, 2026-12-14).

After each batch the gaps it opened are closed before the next batch starts (a gap round between batches), rather than
accumulating into a later round; a gap that is not a class worth closing (a few cards of low play) is registered and
ranked instead (owner, 2026-12-14).
Why: with a compiler that refuses what it cannot say, a refusal is a precise statement of what is missing; closing it
while the batch is fresh keeps the registry's counts honest (`gaps.py rank`) and lets the next batch draw on cards the
closed gaps unlocked. The refusals map to registry rows so the ladder of `language.prelude.composition` applies
unchanged: compose, then prelude, then general IR, then not written.

### The cheaper model for conversion {#authoring.designed.models}

Status: **Designed** (owner's decision, 2026-12-14).

Conversion agents run on a lower-tier model. Why: conversion no longer writes business logic of its own: fragarach
drafts, the packet supplies the nearest cards, and the work is review and correction against the Oracle text and rulings,
which is bounded and is checked from outside (blind scenarios, the blind sample, the ratchet). The judging of
differences, the blind check and the rules questions stay on the strongest model (`authoring.built.models`): they are
where a wrong answer is not caught by anything after it. Whether the cheaper model holds is measured by the same escape
and first-pass rates, per model, in the trial batch.

### What this does to the stages {#authoring.designed.stages}

Status: **Designed**. Built 2026-12-18: the first two rows (`tcg fragarach draft`; `batch-packets.py` puts the fragarach
draft in the packet of a card it drafts, the template draft with fragarach's reasons and gap rows in the packet of one it
refuses) and `drafted-by` on the record. Not yet: the blind scenarios and three-way comparison, the agreement ratchet,
the skill rewrite.

| Today | Designed |
|---|---|
| `template-cards.py --draft`, drafts from lines other cards say | `tcg fragarach draft`, drafts from the Oracle text (`fragarach.*`); the template draft remains for what fragarach refuses (owner, 2026-12-14), and is retired when measurement shows fragarach covers what it does |
| `batch-packets.py` puts the template draft in the packet | puts the fragarach draft, its tier, said-back English and flags in the packet |
| converter writes from the packet | converter reviews and corrects a draft; a refused card goes as today |
| scenarios, blind check, XMage, record | the same, plus blind scenarios written without the draft, a three-way blind comparison, and `drafted-by` on the rows |
| commit gate | plus the agreement ratchet |
| the skill `card-conversion` | rewritten with the architecture (the skills match the architecture, a standing rule of the owner) |
