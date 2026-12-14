# Plan: from the measured grammar to a general, total, reversible front end

Written 2026-12-12 from report 9, report 10 and `docs/design/algebra.md`; **redrafted 2026-12-13 for the owner** after phase 1
and step 2.1a. Where a step depends on an open decision, the recommended answer is assumed and marked so. Numbers are
MEASURED on `work` unless tagged otherwise.

## The goal, and when it is reached

fragarach is a front end whose only product is the typed IR (`CLAUDE.md`, the owner's direction of 2026-12-12). It is reached
when the five layers of `docs/theory.md` hold, each with a measure:

| # | Property | Theory layer | Measure | Now | Done when |
| --- | --- | --- | --- | --- | --- |
| G1 | **General.** Every variation around a verb is a form of a category that every slot of that category takes | 1, 2 | variant functions (report 10); `say gen`: new cells of each sort against the control | 199 variants (3 removed); new cells 639 of 840 (76%), control 227 of 238 (95%), number sort 33 of 106 | no variant functions; for each sort, new cells within 5 points of the control |
| G2 | **Total.** Every card yields an IR; what cannot be read is a typed hole, counted by stage | 4 | cards with an IR (with or without holes); abilities without a hole | 15,282 of 21,854 cards with a full IR (70%); the rest have none | every card has an IR; holes counted by stage (parse, reference, compile, type) |
| G3 | **Reversible.** Rendering a term and parsing it gives the term back; parsing a sentence and rendering it gives the printed wording | 2, 5 | law 1: the circle and `say gen`; law 2: `wording.py` | circle 3,096 of 3,135; wording 75.7% the most common printed form | law 1 on every generated program the IR types allow; law 2 a gate, not a measure (decision 6) |
| G4 | **Bound.** References resolve against the discourse, or are reported ambiguous, never guessed | 3 | `resolve`: bound, ambiguous, unbound, blocked | 654 cards blocked by a reference | the generator also moves subterms that use names; blocked references are holes (G2) |
| G5 | **Stable.** A versioned IR format with a schema generated from `Typed.hs`, compared modulo an equational theory | 5 | `bin/ir test`; the format's version | unversioned | version 1 frozen, with its schema |

Throughout: blind (`dev` numbers only; held-out once per phase), deterministic, and every report claim tagged.

## The rule this plan keeps: one mechanism per category, never one per verb

Step 2.1a (MEASURED: 24 → 33 of 107 number cells) folded three twin verbs, but by changing each verb that takes a count.
Done that way, the 74 slots that take an `Amount` are 74 edits, which is the per-verb work the goal rules out. So every fold
from now on is judged by one more test: **the new form is available in every slot of its category in the same change,
with no edit to the verbs that take it.** The generator checks it: the fold must lift the new cells of the sort in all
its places at once, not in the places that were edited.

How, in GF: a category's record carries the fields every form needs (algebra.md, section 4). Where a form's words go
somewhere no slot can place them, they go to a field the *sentence* places, not the verb. Oracle prints the model:
"gets +X/+X, **where X is** the number of …". A computed amount is then said "X" in any slot, and its definition goes at the end
of the sentence, once. The verb-specific wordings Oracle prints ("gain life equal to …") stay as alternative forms where
they are printed, chosen by the wording measure. They are no longer separate constructions.

Risk to watch (CLAUDE.md, Lessons): a field threaded through every category can make a linearization type, and the
compile, grow. Compile time is a gate.

## The cycle every step follows

1. **Red.** Run `say gen` and the tests of the step's family; the failing cells are the step's backlog.
2. **Fold.** Write the folded form once, for both directions. Delete the variant functions and their named cases in
   `Elab.hs`, `Refs.hs`, `Back.hs` and `Wording.hs`.
3. **Green.** The step is done when all of these hold:
   - no `work` or `dev` card changes its IR (compared card by card with the IR files before the step); a card that changes
     has been read and the change is a fix;
   - the counts on `work` for parsed, compiled and full-IR cards do not fall; `dev` numbers are checked;
   - `say gen` on the same sample: the sort's new cells rise in every place of the sort, no other sort and not the
     control falls; the text check finds no new sentence that reads back as another IR;
   - the laws, `bin/ir test`, the circle and the wording measure do not fall;
   - the grammar has fewer functions, and its compile time has not grown;
   - random programs from `build/programs_work.txt` and random generated sentences have been read.
4. **Report and commit.**

Memory: `harness/measure.py` parses with about 20 processes and was stopped once for want of memory (2026-12-13). A worker
count set in `env.sh` comes before the next long run.

## Order of the phases (the owner, 2026-12-13)

After step 2.1c, totality (phase 5: every card an IR, typed holes by stage) and the frozen, versioned IR format (phase 8) come
next, before the remaining folds. The folds (phase 2, G1) and coverage (phase 4, G2) then continue as ongoing work that fills
holes. `bin/oracle` (`docs/ir-format.md`) is the door other software, the engine project included, probes the compiler by.
Phase 8 before phase 7 means the format may rename constructors in a later version: phase 7 then bumps it.

## Phase 0: foundations — done

Laws without card data (also in CI), names checked against the lexicon, the typed IR, circle and wording measure in `run.sh`.

## Phase 1: the property test — done

`say gen` (`Mutate.hs`): programs no card contains, made by moving closed subterms between abilities, said and read back.
Report 11. To extend in phase 6: subterms that use names, renamed to fit.

## Phase 2: fold the categories (G1)

Each step is one mechanism (above). Order by uses and by what later steps need:

1. **Amount.**
   - a. ~~Count takes a computed number~~ (done, 2.1a).
   - b. Life and damage: `Much`, removing `DealEqual`, `GainLifeEqual`, `LoseLifeEqual` (written, checks not run).
   - c. **One mechanism**: a computed amount said "X" in every `Amount` slot, with ", where X is …" placed by the sentence.
     Merge `Amount`, `Count`, `Much` and `Quantity` into one category (decision 1, taken), singular or plural a field.
     The 1a and 1b placements become printed alternatives of the same form.
   - d. "for each K", "half (rounded up)", "twice", "that much" as forms of the same category: the `…ForEach`, `…Half`,
     `…More` twins go.
2. **Coordination.** "And" and "or" as GF list categories, one per coordinated category.
3. **Time.** One category for durations and times, said before or after (`During : Time -> Clause -> Statement`). In the IR,
   `…Next` and `…Now` become an effect under a duration.
4. **Comparison.** `Compare : Quantity -> Comparison -> Condition`; "at least N" and "N or more" are one form.
5. **Origin and `Move`.** One verb for put, return, exile and shuffle, with where from, where to and how it enters.
6. **Entry and `Create`.** How a thing enters as a set (tapped, attacking, with counters, …).
7. **`Cast` and `Play`**, with Origin.
8. **Resource and `Pay`** (decision 2, recommended).
9. **Past action** ("the exiled card" / "the card exiled this way").
10. **The rest**: `Attacks`, `Prevent`, `Becomes`, `Has`, `Self`, after reading.

Expected afterwards (INFERRED, algebra.md): about 530 grammar functions, down from 889.

## Phase 3: tighten the IR's types (G1, G3) — alongside phase 2

Found by the generator (report 11). The IR should refuse what English cannot say, so that "well typed" means "sayable":

- `OrMore` ("3 or more") is a `Number`: it becomes a range, accepted only where a range is.
- `host` and `basicTypesAmong` take any `Kind`: they take what the rules allow.
- `Kind` does not tell a noun from a modifier: "Legendary" alone stands where "card" stood. The grammar has the split
  (`Noun`, `Attribute`); the IR gains it.
- "1 plus x" reads back as `plusQ(x, 1)`: an equation of phase 7, or a fixed order.

Each is a law in `Laws.hs`, seen to fail first.

## Phase 4: coverage of unparsed sentences (G2)

After the folds, unparsed sentences are measured again. Most contain only known words (report `composition-4`), so the
work is rules that combine, not new phrases. Frames (class levels, chapters: 150 `work` sentences, 0 parsed) get their own
start category. Measure: cards with every sentence parsed (16,195 of 21,854 now).

## Phase 5: totality (G2)

- **5.1** Holes for a whole statement and a whole ability in the IR, and a form for holes in the IR file format.
- **5.2** Each stage that fails (parse, reference, compile, type) leaves a hole with its expected type and what report 10,
  section 6 lists.
- **5.3** The measure becomes per card: an IR with no hole, with holes, and holes counted by stage. Every card has an IR.

## Phase 6: discourse (G4)

`Refs.hs` as theory layer 3: each sentence reads the referents available and adds its own. The generator moves subterms
that use names (renaming them), so the binder is tested on programs no card contains. Blocked and ambiguous references
become holes of phase 5.

## Phase 7: equivalence and one description (G3, G5)

- **7.1** `Wording.norm` becomes an explicit equational theory (definitions, commutativity, renaming); the canonical form is
  its cheapest member. Equality saturation (egg) only if the rules stop being confluent by hand.
- **7.2** Declare each sentence-level construction once, as `Typed.hs` declares words, and keep `Back.hs`'s search only for
  counted exceptions.
- **7.3** The wording law becomes a gate (decision 6).

## Phase 8: freeze the IR format (G5)

A version number and a schema generated from `Typed.hs`, after phase 7, which renames constructors.

## Running alongside

- **Rules citations.** A pinned copy of the Comprehensive Rules in `inputs/`, if decision 4 allows.
- **The engine.** Keep comparing with the engine as an independent check on meaning, wherever its adapter lives.
- **Held-out numbers.** Once at the end of each phase, never in between.

## Decisions

| # | Decision | State |
| --- | --- | --- |
| 1 | Merge `Amount`, `Count` and `Quantity`, with singular or plural as a field | taken by the owner, 2026-12-12: yes |
| 2 | One `Pay` word in the IR | open; recommended yes |
| 3 | Phases 0 and 1 before any folding | taken: the owner started phase 0 (2026-12-12) |
| 4 | A pinned copy of the Comprehensive Rules in `inputs/` | open |
| 9 | "X …, where X is …" used once and the amount written in place are one IR; the renderer says it in place, X only where the place cannot hold it, so 67 work abilities (0.3%) are no longer said in their card's own words. Oracle's choice between the two varies by verb (MEASURED: create 69 X to 29 in place, damage 86 to 256); learning it waits for phase 7 | taken by the owner, 2026-12-13: accept the loss |
| 10 | Phases 5 and 8 after 2.1c, before the remaining folds; and `bin/oracle`, for the engine project to probe the compiler | taken by the owner, 2026-12-13 |
| 5–8 | The engine adapter's home, the wording law, the one ambiguous sentence pattern (`docs/design/algebra.md`) | open; needed later |

## Progress

| Step | State |
| --- | --- |
| 0.1 | done (2026-12-12) |
| 0.2 | done (2026-12-12): `run.sh` runs the `laws` test suite (21 laws; the suite was seen to fail with two of them broken on purpose), `ir test`, `types` and the circle on both sides; CI runs the suite. Every number equals report 8's. `circle.py` parses in parallel: 78 s → 14 s, the same output |
| 0.3 | done (2026-12-12): subtypes, counters, keywords (by shape), keyword actions and mana symbols must be names of the lexicon, from `generated/Names.hs`, which `harness/gf_lexicon.py` now writes beside the GF lexicon. Four new laws refuse misspelt names; each was seen to fail on the old code. MEASURED: 8 more `work` cards get a full IR (15,272 → 15,280): "Doctor's companion" was a hole because the old rule took only keywords that start with a small letter. No other count fell; `dev`, the engine results and every IR read back are unchanged; the circle gains 3 sampled abilities on each side, all of which go round. Found, not changed: hybrid mana is written `W_B` in the IR, a trace of GF's names, where Oracle has `{W/B}`; six keywords are grammar functions, listed by hand in `Typed.hs` (`grammarKeywords`) |
| 0.4 | done (2026-12-12): `harness/wording.py`, run by `run.sh` on `work` only (about 4 minutes: every ability is said). MEASURED (`results/wording_work.tsv`): of 31,245 rendered abilities, 23,648 (75.7%) are the most common printed wording of their IR. Of the 621 IRs printed in more than one wording, 377 (61%) are rendered as the most common. 8,523 of 37,680 rendered sentences (22.6%) appear on no `work` card. MEASURED (read), 40 random sentences that no card prints, classed by their first difference: "return" and "put" swapped 8; sentences split apart (", then" and "and" lost) 6; a reference reworded ("that creature" → "it", "it" → "~") 6; "all" or "each" dropped before a plural 5 (report 9's finding); "from" a zone → "in" 4; "when" → "whenever" 3 (allowed by the owner's decision); clause order 3; malformed English 3 ("red white Soldier", "the top that many cards of", "in among them"); "your opponents" → "an opponent" 2; a modal ability split differently by the measure 1 (an artifact of the measure). These are the classes phase 2 should fix; the measure blocks nothing yet |
| 1 | done (2026-12-12), `docs/reports/generated-11.md`: `Mutate.hs` and `say gen` make programs by moving a subterm of one `work` ability into a slot of the same sort in another; every program is said and parsed back. In `run.sh`: `results/gen_work.tsv`. MEASURED baseline: new cells 628 of 836 (75.1%) said completely, control (cells the corpus fills) 224 of 253 (88.5%); by sort, number 21 of 108 (19%), kind 398 of 490 (81%). Findings for phase 2: the IR's `Kind` has no noun/modifier split; `OrMore` is a `Number`; `host` and `basicTypesAmong` take any `Kind` |
| 2.1a | done (2026-12-12): the count of a thing made or taken from a library (`Count`) takes a computed number, `Equal : Quantity -> Count`; each verb places its words (`anum` before the noun, `post` after it; "the top … of" becomes "… from the top of … equal to"). `DrawEqual`, `MillEqual`, `CreateEqual` removed, and Wording's `createEqual` rule with them. Back tries wrappers in the order of its `transparent` list, so a literal is said "the top three cards". `say gen` now samples by a hash of the cell and of the text, so a card more in the corpus does not move the sample. MEASURED: no card of `work` or `dev` changes its IR; `work` +2 cards with a full IR (15,282), `dev` unchanged; circle and wording unchanged. Generator, same sample, before and after: number cells 24 of 107 → 33 of 106, every other sort and the control unchanged. Still failing in the number sort (MEASURED (read)): about 25 slots that take only a literal `Amount` (size, pay life, prevent, add mana, …), and "N or more" where a number belongs (an IR type bug, report 11). Seen, not fixed: "1 plus x" is read back as `plusQ(x, 1)` |
| tooling | done (2026-12-13): `bin/gates` (save, run, check: the green gates against a snapshot), `bin/q` (SQL over results), QuickCheck in the laws suite (pinned), the Haskell language server for Claude Code. Parsing: a memory limit per parser (2 GB; a sentence over it is "too costly", counted), a cache key of the parsing code alone, and `PARSE=changed`: GF's canonical rules of the old and new grammar name the changed functions and the word sets they can write; only sentences whose old tree uses one or that contain one of the sets are parsed again. MEASURED on step 2.1b: 5,005 of 31,880 texts (16%), 21% of the parse time. Stage times of `bin/gates run` (MEASURED): parse 2 s with the cache, compile 28 s, IR 71 s, generator 229 s: the Haskell side, on one core, is now the wait |
| 2.1b | done (2026-12-13): life and damage take a computed amount as a form of `Much` (`MuchOf`, `MuchEqual`), placed by `Deal`, `GainLife`, `LoseLife`, `PayLife`; `DealEqual`, `GainLifeEqual`, `LoseLifeEqual` removed. `bin/gates check` against 2.1a (MEASURED): no `work` or `dev` card changes its IR; `work` +3 cards with a full IR (15,285); generator number cells 33 → 35 of 106; one more generated sentence reads back as another IR, "you cycle ~ or you cycle another card while …" (the reach of "while"), which contains no word of the changed functions, so its parse is not the step's: it entered the sample with the new cards. Like 2.1a this placed the words verb by verb; 2.1c ("where X is", once for every slot) is the general form |
| 2.1c | done (2026-12-13): one mechanism for a computed amount in any place: "X …, where X is …" with X used once is the same IR as the amount in place (`Wording.unlet`; an exact count, held as both bounds, counts once), and the renderer may say any computed amount as X with ", where X is …" (`Back.sentence`, in a second search after the first 400 proposals, so what was found before is found the same way). `bin/gates check` against 2.1b (MEASURED): 232 work and 36 dev cards change IR, all by that substitution (checked on work), none lost; generator, number 35 → 53 of about 100 cells, new programs said 1,296 → 1,330; circle unchanged but for the wording (decision 9: 67 abilities not in their card's words). Also: two work sentences need over 6 GB and are now counted too costly (their cards had no IR); the generator could deadlock in the parallel phase (cards files are now read whole first: 8 of 8 runs clean); `bin/gates check` fails when a step leaves numbers missing. Not yet: X in costs, keywords and loyalty (the generator's act cells 35 → 33 are such programs) |
| tooling | done (2026-12-13/14): `bin/oracle read` and `say` (`docs/ir-format.md`); `say ir` fixed (the file path and the check joined an ability's lines differently, so no ability of more than one line matched); the wording runs in parallel, byte-identical; on macOS the parsers have no memory limit (it refuses `RLIMIT_AS`) |
| 5, first version | done (2026-12-14): every card has an IR. An ability that a stage could not read is `(unread stage (reasons) text)` in its place (`Core.Unread`, `IR.Unread`; never made by `Elab`); `ir read` and `bin/oracle read` write every card. Stages in order: compile's reasons (parse, reference, compile), then names in scope over the abilities kept, then types, then names again on the IR. MEASURED (`results/total_*.tsv`): 21,854 of 21,854 work cards and 3,871 of 3,871 dev cards have an IR that reads back; full-IR cards unchanged (15,285; 2,641; on work the same text as `ir write`); unread abilities, work 7,728 of 40,894 (parse 6,592, reference 280, compile 92, type 764), dev 1,451 of 7,279. Two laws added (a card with an unread ability goes round; an unknown stage is refused, seen to fail first). Found: the typed IR can drop a name that its body uses ("had a -1/-1 counter on it … draw that many": the condition keeps no name), which `plain` wrote `?`; 1 work ability, now unread at type. Not yet (5.1, 5.2): a hole for one statement; holes that carry the parsed spans and the names in scope |
