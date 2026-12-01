# tcgengine: facts for the final-leg decision

2026-12-01, `master` at `a609cb02`. Written for a reader who has the paper "What formalizing Magic's card
text taught us" (1 Dec 2026) but not the code. Status keys: IMPLEMENTED / PARTIAL / ABSENT / NOT MEASURED.
Queries marked `scratchpad/…` were one-off scripts in the session's scratch folder.

## 1. References and binding

**1a. Reference forms**

| Reference | Form | Example (card) |
|---|---|---|
| target … "that creature" | `(target t SET)`, then `t` | Harvest Pyre: `(target t creature-permanent) (damage this x t)` |
| a choice made on resolution | `(choose c SET :by P …)` | Rankle: `(choose c (permanents (and creature (controlled-by p))) :by p)` |
| what a statement did | `(as NAME STATEMENT)` | Valgavoth's Onslaught: `(as made (for-each i x (manifest-dread m) (yield m)))` |
| a value fixed now | `(let NAME EXPR)` (518 cards) | Captivating Glance: `(let c (enchanted))` |
| "enchanted / equipped creature" | `(enchanted)` | Krovikan Plague: `(put-counters (enchanted) -0/-1 1)` |
| "exiled with this" | `(exile-linked X)`, then `(linked)` | Oblivion Ring: `(exile-linked t)` … `(move (linked) :to battlefield)` |
| X | the atom `x` (from {X} or an `:count x` cost) | Harvest Pyre: `(additional-cost (cost (exile-from g … :count x)))` |
| this object, you | atoms `this`, `you` | Goblin Arsonist: `(damage this 1 t)` |
| last known information | `(was X PRED)` (608.2h), `(holds X PRED)` (false once X has left) | Guan Yu, Gríma |
| the card after it moved | `(new-object X)` (400.7) | Guan Yu: `(move (new-object x) :to library)` |

**1b. Bindings carry a kind:** IMPLEMENTED, checked at compile time.

- Types (`crates/tcg-lang/src/compile/mod.rs:139`, `enum Ty`): `Int, Bool, Player, Players, Object,
  Objects, Target, Targets, Mana, Pred, Cost`.
- Each binding also has a `BindKind` (`crates/tcg-ir/src/prog.rs:61`): `Live` (object references, read
  through LKI after they leave), `Moved` (objects a verb moved, 400.7j), `Result` (a value).
- Probe: `(target t creature-permanent) (gain-life t 3)` → `error: expected [Player], found Object…`

**1c. When a binding happens:** PARTIAL, implied by the form, not represented explicitly.

- Targets in a program's header: announced on cast or activation (601.2c), or when a trigger is put on
  the stack.
- `choose` and `let` in the body: on resolution.
- Trigger-pattern bindings: when the event happens.
- `:if` is an intervening "if" (603.4), rechecked on resolution.
- `effect` sets are fixed when the effect begins (611.2c).
- There's no explicit "time" field in the IR.

**1d. 400.7 identity:** IMPLEMENTED by construction.

- Generational `ObjectId`: an object that changed zones is a new id, and the old id no longer resolves
  (`state.object(o)` → `None`).
- A verb on a stale reference does nothing (no error).
- Reads go through `was` (LKI) or `holds` (false); `new-object` follows the card one step.

**1e. Compiler checks** (probe cards compiled with `tcg check`):

| Case | Result |
|---|---|
| use before binding `(destroy t)` | IMPLEMENTED: `` `t` is not bound `` |
| unused binding `(let n 3)` | ABSENT: `playable` |
| unbound X `(draw you x)`, no {X} in the cost | ABSENT: `playable` (X = 0). Winter, Cursed Rider was withdrawn, not fixed in general; gap row `cost/x-in-nonmana-activation-cost` |

**1f. Linked abilities (607):** IMPLEMENTED via `exile-linked` (writes the link on the source) and
`(linked)` (reads it), rules 406.3, 607.1, 607.2a. Drafts refuse to fill lines linked to other abilities.

**1g. "you":** the controller of the source when the trigger's event is matched.

- `crates/tcg-kernel/src/triggers.rs:456` and `:627`: `Ctx { this: l.source, you: l.controller, it: None }`.
- Delayed triggers use their creator, `d.controller` (`:798`).
- Owner is used only where a form says so (`owned-by`, `owner-of`).

## 2. Equivalence and normal form

**2a. How blind checks compare:** PARTIAL.

- `tcg ir FILE` prints the compiled `CardDef`'s derived `Debug` text. Prelude definitions are expanded
  and binding names erased (CLI help: "names of bindings and prelude definitions gone").
- Commuting clauses are not sorted. Example: Bitter Work's `(and creature (controlled-by you) (power >= 4))`
  against `(and creature (power >= 4) (controlled-by you))` compared as different.
- An agent or the coordinator judges the differences: 20 of 61 pairs in four batches differed in IR, and
  all meant the same.

**2b. The 560 documented forms by family.** Query:
`rg '^#{2,3} ' docs/language-reference.md | awk '/^## /{fam=substr($0,4)} /^### /{c[fam]++} END {…}'`

| Family | Forms |
|---|---|
| Keywords defined in the prelude | 94 |
| Expressions | 87 |
| Modifications | 80 |
| Predicates | 71 |
| Verbs (compiled) | 62 |
| Prelude verbs | 39 |
| Event patterns | 39 |
| Card fields | 26 |
| Statements | 24 |
| Cost parts | 16 |
| Rules of a static ability | 12 |
| Abilities | 6 |
| Prelude selectors | 4 |
| **Total** | **560** (423 compiled + 137 prelude) |

The paper's 62/62/86/33 were IR enum variant counts (`Verb`, `Pred`, `Mod`, `EventKind`), not documented
forms. That's an error in the paper.

**2c. Duplicates:** PARTIAL, suspected.

- `template-cards.py --two-ways` (last run 2026-12-01, `docs/ROADMAP.md` toolchain step 6): 14 Oracle
  texts converted with code of different meaning, 28 written differently with the same meaning.
- Known pair: `play-from-top` against `reveal-top` + `cast-from-top` (Garruk's Horde).
- A full scan is NOT MEASURED: about 2 minutes to rerun `--two-ways`.

## 3. Kernel and language boundary

**3a. Written down:**

- `docs/architectures/v0.5.md` lines 196–200: "**The engine knows only the base rules** (Arena's GRE
  stance). Card behavior is data… **No per-card code.** Every card goes through the generic path."
- `docs/corpus/effects.md` line 3: "**a kernel verb only for a true outlier, and only if it can't be
  composed of simpler verbs.** Everything else is a prelude definition."

**3b. Who owns what:**

- **Kernel:** turns, priority, the stack, state-based actions, layers (613), the replacement and
  prevention pipeline, combat, costs and mana payment, LKI, zones, trigger matching.
- **Language:** 62 compiled verbs and 39 prelude verbs; keywords mostly in the prelude (94).
- `destroy` is a compiled primitive (`crates/tcg-lang/src/compile/verbs.rs:139`); `exile`
  (`cards/prelude.card:13`) and `scry` (`:347`) are prelude definitions.

**3c. `gaps.tsv` classification:** PARTIAL.

- The `cost` column (prelude | ir-form | kernel | card-model) is empty on 584 of 589 open rows; 5 say
  `card-model`. Query: `awk -F'\t' 'NR>1 && $2=="open" {c[$4]++}' cards/gaps.tsv`.
- Open rows by id prefix: prose 439, keyword 118, cost 24, layout 6, type 2.
- Classifying from the rule number alone: NOT MEASURED, and likely not reliable (a 702.x keyword can be a
  prelude definition, an option or a kernel feature). About one agent-hour to classify all 589 rows from
  their descriptions.

## 4. Versioning and migration

| Item | Status | Evidence |
|---|---|---|
| Language version | ABSENT | no version field; card files carry none |
| Codemods | IMPLEMENTED (tooling) | `ast-grep --custom-languages allow --lang card -p … --rewrite … -U` with the card grammar (`sgconfig.yml`); `tcg fmt` |
| Most recent migration | 2026-12-01 | `(manifest-dread $M you)` → `(manifest-dread $M)`: "Applied 21 changes", in 20 files |
| Largest | 2026-11-30 | formatter applied to 2,994 files, with every card's IR compared before and after (8,997, identical) |
| Recheck after a change | IMPLEMENTED | `scripts/check.sh commit` on every commit: compiles every card, lint, layout, random games over the whole pool, all 54 scenario files, the XMage ratchet |

## 5. Definitions (prelude)

**5a.**

- 137 definitions (94 `defkeyword`, 39 `defverb`, 4 `defselector`); 4 are used by no card. Query:
  `scratchpad/prelude_uses.py`.
- Definitions with their own scenarios: NOT MEASURED; no mapping exists. About half a day to map tests to
  definitions.
- Scenario tests with three or more players: 13 tests in 2 files. Query:
  `rg -c '^\s*\(player C' cards/scenarios/*.sx`.

**5b. Top 10 by card files using them:**

| Definition | Kind | Files |
|---|---|---|
| flying | keyword | 1,306 |
| exile | verb | 334 |
| search | verb | 255 |
| reach | keyword | 182 |
| cycling | keyword | 159 |
| indestructible | keyword | 150 |
| menace | keyword | 146 |
| mill | verb | 124 |
| defender | keyword | 121 |
| regenerate | verb | 113 |

Test status per definition is not recorded: NOT MEASURED.

## 6. Verification coverage

**6a. Checks passed:**

| Check | Count | Notes |
|---|---|---|
| Gate | 9,689 playable | every commit recompiles all cards |
| Blind check | not recorded per card | this machine holds 47 (15 + 16 + 16); earlier lists lived in uncommitted `target/` on another machine. NOT MEASURED |
| Scenarios | 2,609 tests | 842–965 distinct card names as test prefixes (two regex variants over `"Name:` prefixes) |
| XMage | 1,426 tests passing (`scripts/xmage-pass.txt`) | distinct cards covered NOT MEASURED, about 5 minutes |

**6b. Verification history per card:** ABSENT; only git history.

**6c. Runtime invariants:** PARTIAL.

- 400.7 identity holds by construction (generational ids).
- `Limits` (`crates/tcg-kernel/src/setup.rs:19`) caps objects, number magnitude, event batches a turn and
  turns.
- 0 `debug_assert` in the kernel; no checked-build oracles (v0.5 B.2 P11 is unimplemented).
- Card conservation and any number of players are checked only by property tests
  (`crates/tcg-harness/tests/it/properties.rs:51` and `:96`) in the gate, not during every game.

**6d. Models:** every translation, blind check and scenario is written by Claude (this session: Opus
5.5). No other model family.

**6e. Three or more players in scenarios:** IMPLEMENTED since `283cd270` (players A–H, attacking a
planeswalker, `cant-attack`). Limitation: a choice of player is answered with the first one offered.

## 7. Corpus accounting and gap data

**7a.** Query: `scratchpad/accounting.py` (`corpus.load()` + `gaps.card_gaps()`):

| Category | Cards |
|---|---|
| Playable (a card file, or vanilla) | 9,689 |
| Blocked by a known gap | 3,460 |
| No known gap (never tried, or not yet classified) | 19,262 |
| Quarantined | 84 |
| **Sum** | **32,495** |

**7b. Full gap sets per card:** PARTIAL.

- `gaps.card_gaps()` computes, for each unplayed card, the union of certain gaps, gaps named by
  conversion attempts, and pattern matches: 1 gap for 3,163 cards, 2 for 268, 3 or more for 29.
- That's known gaps, not proven complete: an agent reports every gap it sees, but a pattern finds only
  one wording.
- The `blocked` column stores 1,726 card-gap pairs named by agents.

**7c. Logged per card:**

- **Stored:** the card file (Oracle text as comments, then code), its raw text and rulings, batch
  membership (`cards/sets/*.tsv`), and blocked ids in `gaps.tsv`.
- **Missing:** tokens per card (only per batch, in ROADMAP prose), forms used (derivable on demand;
  `card-constructs.tsv` is from 2026-11-21), checks passed, error class, disagreements (only prose), and
  the language version.
- Set and year come from the corpus store (`first`, `era`).

## 8. Cost and throughput

**8a.** Tokens from agent usage reports; the coordinator's own review work isn't included.

| Batch | Cards | Written | Conversion | + blind | + scenarios | Per card tried | Per card written |
|---|---|---|---|---|---|---|---|
| snow, power-up, earthbend | 101 | 87 | 633,277 | 127,891 | not recorded | — | — |
| gaps-3 | 109 | 83 | 691,164 | 129,049 | 246,030 | 9,782 | 12,846 |
| drafted-1 | 101 | 86 | 847,445 | 151,273 | 266,159 | 12,523 | 14,708 |
| pieces-1 | 93 | 80 | 750,316 | 138,768 | 238,939 | 12,129 | 14,100 |

Cards a day, from the README's playable counts: 1,702 (11-20) → 4,073 (11-24) → 8,447 (11-25, bulk
templates) → 9,344 (12-01 morning) → 9,688 (12-01 evening: three batches, +344).

**8b. Estimate for the remaining conversion:** none in the docs (searched `docs/ROADMAP.md`,
`docs/architectures/*.md`). Derived only, not modeled: about 22,700 cards (19,262 + 3,460) at 12–15k
tokens per card written, plus the gap pieces they need.

## 9. Agent's view (opinion)

What will hurt most if unchanged is that the compiler accepts things that silently mean something else:

- an X with no source becomes 0;
- an unused binding passes;
- a parameter can be ignored by a definition (manifest dread, 2026-12-01);
- a form can be valid on one path and a no-op on another (exhaust on mana abilities).

Each of the day's errors was caught only by a scenario or a review, and 20,000 more files would multiply
them. First I'd make the compiler reject those classes: an unannounced X, unused bindings, definition
parameters never used. Second, I'd add a language version and a small per-card record (checks passed, at
which version), so a later change to a form tells you which cards to recheck, instead of relying on the
gate's compile-and-play alone. Making binding time explicit in the IR is the deeper fix, but it's a design
question for the owner, not a quick change.
