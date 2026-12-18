# The corpus and its records {#cards}

Status: **Built**, written from the code and data on 2026-12-14. Covers `cards/` (`raw`, `oracle`, `gaps.tsv`,
`verify`, `scenarios`, `rulings`, `sets`), the scripts that build and read it (`scripts/corpus.py`,
`scripts/scryfall-import.py`, `scripts/scryfall_bulk.py`, `scripts/gaps.py`, `scripts/certain-gaps.py`,
`scripts/coverage-map.py`, `scripts/rank-status.py`) and `tcg verify` (`crates/tcg-cli/src/verify.rs`).

What the project plays and how it knows: which cards are in scope, where each lives, what blocks the ones that are not
written, what was left out on purpose, what has been checked about each card that is, and how much of the whole is done.
The language the card files are written in is `language.*`; the pipeline that produces them is `authoring`; the tests, the
gate and the ratchets that read these records are `verification`. Numbers (how many cards, how many playable) change daily
and are **not** written here: each comes from a command named below.

| Thing | Where | Section |
|---|---|---|
| Which cards are real Magic | `scripts/corpus.py`, `target/corpus/cards.jsonl` | `cards.corpus` |
| Oracle text, rulings, sets, images | `cards/raw`, `cards/rulings`, `cards/sets`, `cards/images.tsv` | `cards.raw` |
| A converted card | `cards/oracle/<slug>--<oracle_id>.card` | `cards.files` |
| What blocks a card | `cards/gaps.tsv` | `cards.gaps` |
| Left out on purpose | `docs/corpus/problematic-cards.md`, `quarantine/*` rows | `cards.quarantine` |
| What was checked about a card | `cards/verify/*.tsv`, `tcg verify` | `cards.verify` |
| Scripted games as card evidence | `cards/scenarios/*.sx` | `cards.scenarios` |
| How much is done | `scripts/coverage-map.py`, `scripts/rank-status.py` | `cards.coverage` |

## The corpus scope {#cards.corpus}

Status: **Built**: `scripts/corpus.py` (`SCOPE`, `in_scope`), `scripts/scryfall_bulk.py`.

The corpus is the set of cards that are real Magic for this project: **every Oracle card with at least one paper
printing that is legal or restricted in Vintage**, in Scryfall's query language `game:paper (legal:vintage OR
restricted:vintage)`. The owner's rule, decided 2026-11-20 (a comment in `corpus.py`); until then the scope was
`legal:commander OR restricted:vintage`, and the older analysis documents use that one. Confirmed final by the owner,
2026-12-14.

Why this and not "everything Scryfall lists": the bulk data holds tokens, art cards, memorabilia, digital-only cards,
un-cards and sticker sheets, which are not cards of the game the rules describe. A scope that is a *query*, not a list,
means the corpus is reproducible from a data file, and a card's membership has one reason that can be shown. A scope the
owner chose is a design decision (`principles.owner`).

How it is built:

- `scripts/scryfall_bulk.py` downloads Scryfall's bulk files once (`oracle_cards`: one record per Oracle card;
  `default_cards`: every printing; `rulings`) and caches them in `target/scryfall/` until Scryfall publishes a newer one.
  **Never one request per card**: bulk files and, for a set import, the paginated search (two or three requests); a generic
  client name, a pause between requests, no personal data sent. The reason is etiquette and risk: an IP blocked by
  Scryfall stops the project's data.
- `python3 -I scripts/corpus.py` builds `target/corpus/cards.jsonl` (git-ignored): one JSON object per in-scope card with
  its faces, keywords classed by the CR (`702` keyword ability, `701` keyword action, ability word, token, layout, flavor),
  first printing, era, `edhrec_rank` (the play rank that orders the work, `principles.ordering`), sets, and `ours`.
  `game:paper` is computed from the printings: an Oracle record's own `games` describe one printing only.
- **`ours`** means "has a `.card` file, or is a vanilla or basic card read from `cards/raw`" (`corpus.ours`). It is a file
  fact, not a gate verdict: a card whose file the kernel refuses (`engine.db.gate`) is still "ours" here. The playable
  count is the harness's pool run through the gate (`tcg pool`).

The two documents that state the scope differently: `docs/corpus/problematic-cards.md` still says
`legal:commander OR restricted:vintage` for Shahrazad; the code (`corpus.py`) is the later and the one that decides.

A card is identified by its **Oracle id**, never its name: names repeat (a token and a card, an art series card, a card's
faces), the Oracle id does not (`cards.files`). For a reversible or double-faced card the id is the first face's.

## Raw data: Oracle text, rulings, sets {#cards.raw}

Status: **Built**: `scripts/scryfall-import.py`; read by `crates/tcg-harness/src/lib.rs` (`parse_raw`) and the scripts.

| Folder | Holds | Written by |
|---|---|---|
| `cards/raw/<slug>--<oracle_id>.txt` | the Oracle fields of a card: name, layout, per face: mana cost, type line, P/T, loyalty, color indicator, Oracle text; keywords | the importer |
| `cards/rulings/<same stem>.txt` | Scryfall's rulings, when there are any | the importer |
| `cards/sets/<set>.tsv` | collector number, Oracle id, name, per set | the importer (`corpus.py` writes the same format, but to `target/corpus/sets/`) |
| `cards/images.tsv` | Oracle id, name, image URL for the web simulator | the importer (a set's printing), `scripts/scryfall-images.py` |
| `cards/token-images.tsv` | token image URLs, keyed as the session knows them | `scripts/scryfall-token-images.py` |

The raw file is the **input** of conversion: an author reads Oracle text and rulings from it, never from memory or a
card file. It is also what `tcg check` compares a card file's printed fields against, and it is the card definition itself
for a card with no rules text (vanilla cards, and a basic land whose only text is its mana reminder, 305.6): `parse_raw`
refuses any other (`Skip::HasRulesText`), and `vanilla_pool` builds those cards directly. Such cards have no `.card` file
and so no row in the verification record (`cards.verify`).

Importer rules: cards already in `cards/raw` are left alone unless `--refresh` is given (then the changed Oracle text is
reported); tokens, double-faced tokens, art-series cards and emblems are not cards (`NOT_CARDS`) and are never imported;
a multi-face card keeps the first face's Oracle id and lists each face.

## Card files {#cards.files}

Status: **Built**: `cards/oracle/`, `crates/tcg-lang` (`language.ir.card-file`), `crates/tcg-harness/src/lib.rs`
(`oracle_pool`).

One file per Oracle card: `cards/oracle/<slug>--<oracle_id>.card`. The slug is the lowercased name with every run of
non-alphanumerics as one hyphen (`2-mace--629fe1be-…`), the Oracle id makes the name unique, and the same stem names the
card's raw file, rulings file and its rows in the record. A reprint is the same file, since Oracle text is the same.
A double-faced, split, adventure or prepare card is one file (its faces are nested forms). The folder is flat.

The file's format is `language.ir.card-file`; the language is `language.*`; how to write one is the skill
`card-conversion`. What the corpus needs to guarantee about the files:

- **Every checked-in file compiles.** `oracle_pool` panics on a file that does not (`oracle_pool_skipping` is for tools
  that must run while cards are being written), and the commit gate refuses a tree where one does not (`tcg verify gate
  --check`: "N card files don't compile").
- **The file's `oracle-id` and printed fields match the raw file.** `tcg check FILE` compares them and reports `playable`
  or the capability gap (`gated: ...`); the check is how a typo in a cost or a loyalty is found.
- **The Oracle text leads the code.** Each ability is preceded by a comment with its Oracle sentence; the language server
  indexes them, so "how has this sentence been said before?" is a query (`language.tools.lsp`). Reminder text is ignored:
  the rules come from the Oracle text.
- **Layout is canonical** (`tcg fmt`; the gate checks it) and the card lint passes (`scripts/card-lint.py`: mistakes that
  compile). Both are in the commit gate (`verification`).
- **A card is never written approximately** (`principles.never-approximate`): a card that cannot be said exactly has no
  file and a row in the gap list.

Why a file per card with the Oracle id in the name: a corpus of tens of thousands of small independent files is mergeable
(batches of agents write disjoint files), diffable (a card's history is `git log` of one path), and reviewable (the unit
of review is the unit of identity). Why not the name: names are not unique and change with errata.

The prelude (`cards/prelude.card`) is **not** a card file: it holds the definitions the cards compose from
(`language.prelude`), and a change to it is a change to the corpus version (`cards.verify`).

## The gap list {#cards.gaps}

Status: **Built**: `cards/gaps.tsv`, `cards/gap-aliases.tsv`, `scripts/gaps.py`, `scripts/certain-gaps.py`.

`cards/gaps.tsv` is the registry of everything a card is waiting for, one row per missing piece, under a **stable id**.
It answers "what blocks which cards" and it is the reason a blocked card is a *report* and not a file
(`principles.never-approximate`): the ranking of what to build next is only as good as the registry's record of what
each blocked card needs.

Columns (`scripts/gaps.py`, `COLUMNS`; a row with a lost tab is an error):

| Column | Meaning |
|---|---|
| `id` | stable: `layout/NAME`, `keyword/NAME`, `cost/SYMBOL`, `type/NAME` (**certain** gaps, generated from card data), `prose/NAME` (curated: a sentence or construct), `quarantine/NAME`. Curated rows also exist under other prefixes (`ability/`, `pattern/`, `pred/`, and `cost/` or `keyword/` rows not found from card data); the prefix is a convention, the id is what counts |
| `status` | `open`, `built`, `quarantine` |
| `rule` | the CR rule(s), checked with `cargo cr` |
| `cost` | what building it takes: `prelude`, `ir-form`, `kernel`, `card-model`, or empty until classed |
| `cards` | corpus cards with it: certain gaps exactly; prose gaps by their pattern |
| `sole` | open rows: cards for which it is the only known gap |
| `blocked` | Oracle ids of cards a conversion attempt reported blocked by it |
| `pattern` | prose rows: a case-insensitive regex over the Oracle text of all faces, naming the template |
| `description` | what is missing, in rules terms |

Certain gaps are read from Scryfall's structured fields, not from prose: a layout the card model lacks, a mana symbol the
cost parser rejects, a card type the capability gate refuses, a keyword the language does not have
(`scripts/certain-gaps.py`). They are certain because no reading of the text can make the card playable.

How a gap is **opened**:

1. A conversion that cannot be exact reports each missing construct as one TSV line
   (`CARD NAME`, `GAP_ID`, `CR RULES`, `SENTENCE`), with an existing id or `NEW:kind/name` named after the rules concept.
   Every missing construct of the card is listed, not only the first.
2. The coordinator runs `python3 -I scripts/gaps.py register FILE`: each card's Oracle id joins the row's `blocked`
   column, a `NEW:` id becomes a row with the report's rule number and sentence (the script does not check the rule: the author does, with `cargo cr`). Without this step blocked cards exist
   only in a report and the ranking undercounts them. The converter does not edit `gaps.tsv` (other agents work in parallel).
3. Probe and census reports add rows through `gaps.py merge`, under canonical ids (`gap-aliases.tsv` records each merge
   decision), then `sync`.
4. A gate check added because a construct compiles but the kernel has no exact behaviour for it comes with a row
   (`engine.db.gate`, policy).

How a gap is **sized and ranked**: `gaps.py sync` recomputes `cards` (and the certain rows) from the corpus store; `sole` is
the count of cards for which the row is the only known gap, where a card's known gaps are its certain gaps, the open rows
that name it in `blocked`, and the clean rows whose `pattern` matches its text (`card_gaps`). `gaps.py rank` orders open
rows by `sole`. A pattern that matches a card we already play is **loose**: it is too broad or the construct is partly
built, so it classifies nothing until repaired (`gaps.py loose`). General or one-off: 10 or more cards is general, 2 to 9
recurring, 1 a one-off (skill `card-conversion`, section 13).

How a gap is **closed**: build the construct (the ladder, `principles.composition`), convert the cards it was blocking, run
`gaps.py sync`. A certain-kind row that no card has any more becomes `built` automatically only when the language has the keyword (or models the layout); otherwise `sync` leaves it as it is, and a curated row's status is set by hand.
`status: quarantine` rows stay (`cards.quarantine`). Rows are never deleted: a `built` row keeps its id so that a report,
a commit message or a card's record that names it still resolves.

Commands: `gaps.py list [KIND]` (open first), `rank [N]`, `show ID` (the row and up to 20 matching cards), `loose`. Bare
`gaps.py` prints its help: it rewrites the registry, so `sync` must be asked for by name. The counts per `cost` class are
read with `gaps.py`, not copied here.

Trap: the registry's count is as stale as the last `sync`; a number quoted from it comes with the command (`CLAUDE.md`).

## Quarantine {#cards.quarantine}

Status: **Built**: `docs/corpus/problematic-cards.md` (the table), rows with `status quarantine` in `cards/gaps.tsv`.

Some cards are left out **on purpose**, by the owner's decision. Each would need machinery that no other card needs, or
reaches outside one game. They are not gaps to close set by set; they are decisions, revisited only on purpose, and a set's
status counts them as not playable. `docs/corpus/problematic-cards.md` is the table with each card's reason and rules; the
table is policy text that no code shows, so it stays a document.

| Group | Why | Rules (from the table) |
|---|---|---|
| Karn Liberated | a game that ends and begins again with state carried across | 728 |
| Shahrazad | a subgame inside the game; also outside the scope | 730 |
| Bludgeon Brawl | a granted keyword cost and bonus per object, for one card | 301.5 |
| Dungeons, venture, the initiative (quarantined by the owner, 2026-11-20) | cards from outside the game with a marker and room abilities; the initiative is the Undercity dungeon | 309, 701.49, 727 |
| Stickers, attractions, and cards that refer to them | not cards in the engine's sense | 123 |
| Digital-only mechanics (seek, conjure; owner, 2026-11-23) | printed for digital play with no paper rule | none |

How quarantine is carried in data: a `quarantine/NAME` row (`dungeons`, `stickers`, `granted-equip`,
`restart-the-game`) with the Oracle ids of the cards in `blocked`; some prose and keyword rows of the same cards
(`keyword/venture into the dungeon`, `prose/the-initiative`, `prose/completed-dungeon`, `prose/seek`, `prose/conjure`)
carry `status: quarantine`. **Designed** (owner, 2026-12-14): every quarantined row takes a `quarantine/` id, so the
group is visible by id; the prose and keyword rows above are merged into or renamed under `quarantine/`. `gaps.card_gaps` and `rank-status.py` leave quarantined cards out of the "blocked by a known
gap" count and count them apart.

Rules for an agent: a card that needs a quarantined mechanism is **blocked with the quarantine id** (`quarantine/dungeons`)
and the rest of it is not written; **do not build or convert** a quarantined mechanism, and do not "just do the easy
half". Why: the rows were decided one by one for cost, not for difficulty; a half-built dungeon is an approximation
(`principles.never-approximate`). Changing the list is the owner's decision (`principles.owner`).

## The verification record {#cards.verify}

Status: **Built**: `cards/verify/*.tsv`, `cards/verify/README.md` (the column table), `crates/tcg-cli/src/verify.rs`
(`tcg verify`), `scripts/verify-backfill.py`.

Nothing about a card's verification lives only in a report or an uncommitted folder: it is a row, in a file, in git. One
row is one fact: *this card, at this hash, passed or failed this check, with this evidence*. Why a record at all: the
project's measure is calibration (`principles.calibration`), and "the cards checked" is only meaningful if it says which
text of the card was checked. A pass on yesterday's file says nothing about today's.

**Format.** A TSV per check run, named `DATE-CHECK[-LABEL].tsv` (a number is appended when the name is taken), with `#`
comment lines saying where it comes from, then a header of the 14 columns, then rows (files written before 2026-12-18
have the first 13; their rows read with `drafted` empty, `authoring.designed.drafted-by`). The columns are in
`cards/verify/README.md` and `verify.rs` (`COLUMNS`), not repeated here. The vocabulary is closed and checked on write and
on read (`invalid`): an unknown check, result or class is refused, never written.

| Check | Results | Evidence (`ref`) |
|---|---|---|
| `gate` | `pass`, `refused` | none: compiles and playable (`engine.db.gate`), or compiles and refused |
| `blind` | `equal`, `equivalent`, `wrong`, `second-wrong`, `both-wrong`, `differs`, `blind-refused`, `not-written` | the blind conversion file |
| `scenario` | `pass`, `fail` | `cards/scenarios/FILE::test name` |
| `xmage` | `pass`, `fail`, `error`, `known`, `disputed`, `ambiguous` | the XMage test name |
| `audit` | `right`, `wrong` | a report |

A `wrong` result needs a **class** (one per row; two errors are two rows): the card is right and something else is wrong
(`kernel`, `compiler`, `runner`, `test`), or the card is wrong (`approximation`, `data`, then the first match among
`identity`, `condition`, `sequence`, `choice`, `n-player`, `scope`, `value`, `form-meaning`), or `other` with a note that
becomes a class proposal. The classes are what a report's error census counts.

**Append-only.** A file is never edited. A correction is a newer row; the **latest row per (card, check, ref)** wins, files
read in order of their name without `.tsv` (so `DATE-CHECK` comes before `DATE-CHECK-2` and `DATE-CHECK-LABEL`) and rows
in file order (`read_record`, `latest`). Why: history that can be rewritten is not a record; an audit that finds a wrong
card must leave the earlier "pass" visible.

**The card hash and the corpus version.** A row carries `hash` (the card hash: the normal form of the whole card and of
the prelude keyword definitions it names, 16 hex digits) and `lang` (the corpus version: the prelude's definitions, the
keywords' compiled abilities and the form signatures). They answer different questions: did *this card's meaning*
change, and did *the language around every card*. Both are defined in `language.normal.card-hash` and
`language.normal.corpus-version`; layout, comments and binding names change neither. `?` marks a hash that could not be
recovered (backfilled rows, or a card that did not compile when the row was written). `commit` is HEAD, with `+` when
`cards/` (other than `cards/verify/`) or `crates/` had uncommitted changes; `kernel` is the last commit touching
`crates/tcg-kernel`.

**Subcommands** (`tcg verify`, release build):

| Command | Does |
|---|---|
| `hash FILE...` | prints each file's hash and the corpus version |
| `record --check C --result R ...` | writes a run file with one row per card file; `--from TSV` for one result per line; refuses an invalid row |
| `gate --write` / `--check` | `--write` adds a gate row for every card whose hash or gate result has none; `--check` fails if one has none, or a row is invalid, or a file does not compile |
| `scenarios [--files PREFIX]` | runs `cards/scenarios` and writes a row per test whose result or card hash changed; the card is the test name's part before `:` |
| `xmage` | from `target/xmage/report.tsv` (run `tcg xmage` first): a row per card a test names, when its result or hash changed; a failure listed in `scripts/xmage-known.txt` records `known` |
| `stale [--check C]` | rows whose card hash changed since (**stale**); for blind and audit rows also the kernel commits since that touched a form the card uses |

**Gate rows only when something changed.** `scripts/check.sh commit` runs `tcg verify gate --check`, which fails when a
card's current hash has no gate row; the author runs `gate --write` and commits the new file. So a card edit that changes
meaning is visible in the record as a new gate row, and one that does not (a comment, a reformat) is not. Mechanical checks
write rows only when a result or a hash changed, so the record stays small.

**Stale.** A row is stale when the card's hash is no longer the one it was written for: its evidence is about text that is
gone. For blind and audit rows, which depend on the kernel too, `stale` also ranks by "kernel-touched" commits since, an
approximation (it compares the identifiers a commit changed with the forms the card uses) and "a ranking for re-audit,
not a verdict".

**Blind check workspace** (`scripts/blind-workspace.py`, `scripts/sample-unchecked.py`, `scripts/census-blind.py`): a git
worktree from which a sample's card files, the files naming them and their record rows are gone, so a blind converter
cannot find what it converts (three leaks in the first audit were searches outside the copy). The protocol is
`authoring` and the skill `card-conversion`, section 15.

Traps:

- The record covers `.card` files. A vanilla or basic card read from `cards/raw` has no file, hash or row.
- `verify.rs` computes "forms a card uses" for `stale` from the `Debug` text of the compiled card (`variants`), a case
  of the Debug-text trap of `engine.state.designed` ("no meaning read from Debug text").
- A change to the compiler that changes the IR of many cards makes many gate rows at once. That is correct: the cards did
  change.

## Scenarios as card evidence {#cards.scenarios}

Status: **Built**: `cards/scenarios/*.sx`, `cards/scenarios/README.md` (the format, with its actions and assertions),
`crates/tcg-harness/src/xmage.rs` (`run`, `parse_assert`, `Dialect::Scenario`), the test `card_scenarios_pass` in `crates/tcg-harness/tests/it/scenarios.rs` (run by the gate's tests).

A scenario is a small scripted game with exact expected results, written for a card from **outside**: the author sees the
Oracle text (`cards/raw`), the rulings (`cards/rulings`) and the rules (`cargo cr`), and **not the `.card` files**.
Each expectation is derived before the scenario runs. Why: a card and its test written by the same reader share the same
misreading, and two translations agreeing is not the same as being right (`principles.calibration`). The author who has
not seen the code can only be right or wrong about the rules.

- One file per batch (or per audit, per gap round, per feature). A scenario's name starts with the card's name, then `:`,
  and tests one sentence of the text or one ruling; `tcg verify scenarios` attributes each to its card by that prefix, so
  a scenario with another name tests no card in the record.
- The format is that of the translated XMage tests: `(test NAME (player A ...) (action ...) (assert ...) (stop ...))`,
  players `A` to `H` in turn order (n players, `principles.n-players`), choices queued per player and spent in the order
  asked, Commander when a player has `(commander ...)`. An optional choice nobody scripted stops, so every pick is stated.
  The full list of actions and assertions is the README, not repeated.
- **Prefer cases where a plausible wrong card would differ**: "up to", "another", "you may", whose creature, which zone, a
  target that became illegal, zero of something, the second one this turn.
- A failing scenario is judged by the rules: the card, the engine, the runner or the scenario is wrong. Only a scenario
  that is itself wrong is changed, and the reason is said; one the runner cannot express is left out and reported. A card
  is never bent to a scenario that contradicts the rules.
- The gate runs every file in `cards/scenarios/` (`verification`). While writing: `./target/release/tcg xmage --file
  cards/scenarios/FILE.sx --show [--only NAME]`; `TCG_XMAGE_TRACE=1` prints every decision, `TCG_XMAGE_LOG=1` the event log.

Scenarios also carry class checks: a mistake found in one card gets a scenario that fails if it comes back, next to the
lint or compiler check that sees it by shape (`principles.classes`).

## Coverage {#cards.coverage}

Status: **Built**: `scripts/coverage-map.py`, `scripts/rank-status.py`, `scripts/gaps.py` (`card_gaps`).

How much of the corpus is playable, and why the rest is not, is *measured*, never written into a design document.

| Command | Prints or writes |
|---|---|
| `python3 -I scripts/coverage-map.py` | `docs/coverage.svg` and the key numbers in the README between its `coverage:start` and `coverage:end` markers: cards (playable, blocked by a known gap, quarantined, not yet attempted, by era), rules (implemented with a test, without, partial, missing, not reviewed: `docs/cr/annotations.json`), gaps (sized by cards), keywords |
| `python3 -I scripts/rank-status.py [CUTOFF...]` | for the cards with `edhrec_rank` up to each cutoff: how many are playable, with a known gap, quarantined, or with none known; the milestone measure of the plan (default cutoff 5000) |

Both read the corpus store and `cards/gaps.tsv`, so they are only as current as `corpus.py` and `gaps.py sync` were run.
Standing rule (`CLAUDE.md`): after a batch of cards or a new construct, regenerate the coverage numbers, update the
Status table of `docs/MASTER_PLAN.md`, and update `docs/ROADMAP.md` if an item there closed. A number in a report comes with
the command that produced it.

"No known gap" is not "playable": a card nobody has attempted may be blocked by something not yet in the registry
(`gaps.py` calls this not classified). The classification pass exists to shrink that share (`principles.ordering`).
