# Session report 9: an outside review against the promise

A reviewer with no context from earlier sessions read the documents, looked at the code and sampled `work` outputs, then
judged the project against its promise: a reversible compiler from Oracle text to a typed IR and back, the IR stable
enough for other software. Nothing was changed, rebuilt or rerun. Only `work` outputs were opened; no `dev` or held-out
text was read.

Numbers taken from earlier reports are marked as such. The rest were counted for this report.

## Verdict

The promise is partly kept (INFERRED). Two of the hops really run both ways. The middle hop, from grammar tree to program
and back, is a forward compiler plus a search whose results are checked: not one relation read in two directions. The
typed IR is a well-made prototype, not yet a stable interface.

## Each hop

| Hop | Both ways? | Where |
| --- | --- | --- |
| English ↔ GF tree | Yes: one grammar | `grammar/Oracle*.gf` |
| GF tree → core program | Forwards only, untyped `App String [Term]` | `passes/app/Elab.hs` (969 lines, 61 KB) |
| core program → GF tree | A search: up to 400 proposals, each compiled again, the first that gives the same program is kept | `passes/explore/Back.hs` |
| core ↔ typed IR | Yes: each word declared once as a prism | `Invertible.hs`, `Typed.hs` |
| typed IR ↔ file | Yes: 15,272 of 15,272 work cards read back the same (MEASURED, report 8) | `Sexp.hs` |
| typed IR → engine | One way, as a consumer should be | `Engine.hs` |

The search is safe, because nothing it proposes is believed unchecked, but every construction has to be taught twice:
once in `Elab.hs`, once in `Back.hs`. Report 8 says the same ("Layer 2 is the one real distance from the theory").

## Findings

### 1. The IR is not yet "deep"

It is a typed, normalised syntax of Oracle, not a model of what the rules do (INFERRED, from `IR.hs` and `Typed.hs`).

- Many words have the shape of phrases: `staysTappedNext`, `cantAttackOrBlock`, `attacksDespiteDefender`.
- Idioms reach the IR's vocabulary: `idiomMayStayTapped`, `idiomLookAtTopAnyTime`, `idiomAnyPlayerMayActivate`.
- By the owner's decision, keyword actions stay words, so their meaning is left to the engine.
- Equivalence is one hand-written rewrite file (`Wording.hs`), not the saturation that `docs/theory.md` proposes.

For a translator this is defensible. "Deep" overstates it.

### 2. The IR is not yet "stable"

MEASURED:

- The typed IR, the renderer and the round trip live in `passes/explore/`. `run.sh` does not build or test them.
- `passes/passes.cabal` has eight executables and no test suite. No tracked file is a test.
- `docs/ir-format.md` is 37 lines, with no version number and no schema.
- Names from the lexicon (subtypes, counters, keywords) are plain strings in the IR, so a misspelt one is accepted
  (report 8 says the same).

### 3. Rendered text is English that parses, not Oracle wording

The circle parses the rendered English with the same grammar that made it. Where the grammar accepts phrasing that Oracle
never prints, the circle cannot see it.

MEASURED: in `build/circle_said.tsv` (the work sample), at least nine sentences drop "all" before a plural object,
for example:

> Cleanfall, "Destroy all enchantments." → `destroy enchantments .`

Others: `destroy creatures .`, `destroy lands .`, `destroy tokens .`, `destroy artifacts and enchantments .`.

According to report 8, 26.2% of work abilities come back in other words. The only guarantee for those words is that they
give the same IR. The renderer keeps the first proposal its search finds, and nothing ranks the proposals by how Oracle
words things. The theory's second law (parse, then render, gives the sentence back up to normalization) is not tested
anywhere.

### 4. The grammar lists combinations instead of composing them

MEASURED: `grammar/Oracle.gf` declares 864 functions. Many are one verb repeated with an amount or a modifier attached:

| Family | Functions |
| --- | --- |
| "equal to …", once per verb | 13: `DealEqual`, `DrawEqual`, `MillEqual`, `DiscardEqual`, `GainLifeEqual`, `LoseLifeEqual`, `CreateEqual`, `AddManaEqual`, `PutOnEqual`, `EntersWithEqual`, `PowerEqual`, `ToughnessEqual`, `PTEqual` |
| `Create…` | 11, among them `CreateAttacking`, `CreateTappedCopy`, `CreateCopyAttacking`, `CreateCopyExcept`, `CreateWithAbility`, `CreateWithBoth` |
| `Prevent…` | 12, among them `PreventTo`, `PreventBy`, `PreventToYou`, `PreventToAndBy`, `PreventToAndByNow` |
| `Gets…` | 3: `Gets`, `GetsForEach`, `GetsMore` |

Report 8 noticed this ("Wording is still in many"), but merged the variants only one layer down, in the typed IR. The
grammar and `Elab.hs` still list them by hand.

Oracle templating is uniform, which is why a compositional grammar should be enough (INFERRED). That means:

- one amount category ("2", "X", "equal to that creature's power", "for each Elf") that every verb taking a number accepts;
- one token description (tapped, attacking, a copy of, with an ability) for one `Create`.

GF can put "draw X cards" and "draw cards equal to X" in one function, through its discontinuous constituents.
`composition-4.md` reached the same conclusion: a rule that combines known words wins more than a new function. Since
then, failures have tended to become new functions anyway (INFERRED, from the families above).

### 5. The project is measured against the corpus, not driven by tests

Regression is checked by corpus counts (`results/`) and by `bin/ir test`, which checks that every IR file reads back the
same. The loop is: read failures, add a rule, rerun the counts.

A corpus only exercises combinations that are printed on some card. If `MillEqual` exists but the same amount with another
verb never appears in `work`, nothing tests that combination, and nothing notices that it is missing. This is the
mechanism behind finding 4 (INFERRED).

The typed IR makes a stronger test possible: generate random well-typed IR terms, render each one, parse it, and require
the same term back. Such a test:

- measures generality directly: a grammar of per-verb variants fails at once on combinations the corpus lacks;
- reads no card text, so the rules about `dev` and held-out cards are not touched;
- turns the theory's first law into a test that can be run, not a sampled percentage.

### 6. Coverage, for scale

From report 8, MEASURED on work:

- 15,272 of 21,854 cards with text (69.9%) have a full IR. The rest never reach the IR.
- Of the abilities sampled from cards with a full IR, 98.8% survive English → IR → English → IR.
- Programs with a hole are not rendered at all.
- No number is given for whole cards going all the way round.

### 7. Correctness has no independent check

If the forward compiler misreads a card and the renderer misreads it the same way, the circle still passes. The only
independent check is the engine: 4,308 of 4,767 work cards that the engine also has get the same normal form (MEASURED,
report 8), plus cards read at random by people. For "use in other software" this matters more than any of the fixes below
(INFERRED).

### What is good

- The working rules: `work`, `dev` and held-out cards kept blind; failures reported, never guessed; typed holes that
  carry their context; claims tagged.
- The types have paid off: they found a wrong binding in the forward compiler, and the circle found another (report 8).
- The prism layer (`Invertible.hs`, `Prism.hs`) is a clean way to keep the two directions from drifting apart.
- The reports are honest about their gaps.
- The codebase is small: 108 tracked files, 23 of them Python, 21 Haskell and 7 GF, about 11,500 lines in all.

## Proposed order (INFERRED)

1. **Render Oracle wording.** Two options: a strict concrete syntax for rendering beside the lenient one for parsing, or
   ranking proposals by how often each wording is printed on `work` cards for that IR term. The law to measure then
   becomes "the rendered sentence is the most common printed wording of its IR". Exact text is not the right law, since
   the owner decided the IR does not record wording without meaning. This fix is small.
2. **Move the IR into `run.sh` and tests**, and check lexicon names against the generated lexicon. Mechanical, low risk.
3. **Make the grammar compositional, driven by property tests on the IR.** Fold each family of variants into one function
   with an amount or a description argument. This shrinks both the grammar and `Elab.hs`, and gives the work a real
   test-driven cycle instead of a coverage percentage. The corpus counts stay as an outer check that nothing regressed.
4. **One description for tree ↔ program.** Rather than a better `Back.hs`, remove the core language: map GF functions
   straight to IR constructors with the prism machinery, and make discourse (binding names forwards, choosing how to say
   each mention backwards) one pass with an explicit inverse. Some constructions may not invert cleanly, for example a
   target named mid-sentence but bound at the head, or "each player may". Those stay as counted exceptions handled by
   search. The current circle results and `bin/ir test` give an exact regression target. This is the largest step:
   weeks, not days.
5. **Freeze the format**: a version number, and a schema generated from `Typed.hs`. Not before step 4, which will probably
   rename constructors.

Throughout: keep the comparison with the engine running as a standing metric, because it is the only check that does not
come from this project's own grammar.

## After these steps

The claim would then hold for the cards covered (INFERRED): one typed, versioned IR, reached from Oracle text and rendered
back to it by a single declared relation, with every failure counted. Still open even then:

- the 30% of cards without a full IR;
- rendering programs with holes, for example as a marked placeholder;
- equivalence by saturation, needed only if `Wording.hs` grows past what a person can read.
