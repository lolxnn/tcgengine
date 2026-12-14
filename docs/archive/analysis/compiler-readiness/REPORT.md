# Readiness for an Oracle → card-source compiler

2026-12-10, at commit `ab37664d`. Regenerate with `docs/analysis/compiler-readiness/run.sh`. It fills the numbers of
`REPORT.template.md`; the prose, and the few numbers quoted from older reports, are written by hand.

**MEASURED** means a script here computes it. **MEASURED (read)** means Claude read and classified a stated sample; the
labels are judgement. **INFERRED** means neither. Percentages without an interval are counts over the whole corpus, so
they have no sampling error; their uncertainty is in the method, and is stated.

## Answer

The data to mine is in good order: comments match Oracle text, and repeated abilities are written consistently. **But a
compiler that mines sentence patterns and fills in their slots would convert about 4.5% of the cards that have no
known gap.** Even if every matched sentence could be translated, the ceiling is 16.1%. Most Oracle sentences are
nearly unique: 84% of the sentence skeletons the unconverted cards need occur only once among them.

So the proposal holds only if the compiler has a real grammar that composes sentences from smaller parts. Splitting
sentences into rough clauses already doubles the ceiling, to 34%. How far a real grammar gets is not measured here.

## Verdicts

| # | Measurement | Verdict | Why |
|---|---|---|---|
| 1 | Comment integrity | **READY** | 99.88% of Oracle lines are in the comments word for word |
| 2 | Pairs and trust tiers | **READY** | 94.7% of abilities have a form of their own; alignment is per ability, not per sentence |
| 3 | Sentence skeletons | **GAP** | A few hundred cover half of the sentences, but the tail does not flatten |
| 4 | Coverage of unconverted cards | **BLOCKER** for whole-sentence productions | 9.1% of cards with T1, 16.1% with T1+T2 |
| 5 | Cluster consistency | **READY** | 94.9% of clusters have one form; at least 83% of the rest are only notation |
| 6 | Slot substitution | **GAP** | Works in 92.3% of clusters, but reaches 15% of non-keyword abilities |
| 7 | Reference resolution (R2) | **GAP**, the main design risk | Consistent where text repeats; most text with references does not repeat |
| 8 | Drafter baseline | **READY** | Measured: 1.9% of cards whole, no error in its blind checks |
| 9 | Integration points | **GAP** | Small changes, but a card with a hole would be counted as played today |

## Key numbers

| | |
|---|---|
| Cards whose comments hold all their Oracle text | 99.8% of 11,456 |
| Sentences in pairs | 25,990 |
| Skeletons for 50 / 80 / 95% of converted sentences, keywords aside | 1,092 / 6,265 / 9,123 |
| Unconverted cards (no known gap) with every sentence matched | T1 9.1%, T1+T2 16.1% |
| Unconverted cards (known gap) with every sentence matched | T1 0.6%, T1+T2 0.7% |
| Consistent clusters | T1 94.4%, T2 96.9%, T3 93.2% |
| False positives among structural disagreements | 83%, up to 91% if the unclear ones are equivalent |
| Clusters with really different meanings | 0.5%–0.8% |
| Free productions | 1,122, of which 982 are not keywords |
| Unconverted cards (no known gap) they cover | T1 2.0%, T1+T2 4.5% |
| Skeletons for 50 / 80 / 95% of unconverted sentences | 3,356 / 14,972 / 20,948 as whole sentences; 201 / 5,080 / 15,249 as clauses |
| T2 noise | about 1 card in 100 wrong (0.2–5.4%) |

## 1. Comment integrity (MEASURED)

For each card, the comments and the `cards/raw` text were compared with reminder text and line breaks removed.

- 11,033 cards match exactly. 403 more hold the full Oracle text plus other text, such as notes.
- 20 cards miss something: 27 lines of 22,034 (missing 25, punctuation 2). The missing ones are mostly
  keyword lines or modes left out of the comments. "Punctuation" is a minus sign typed as a hyphen.
- No stale errata, paraphrase, or split or merged sentence was found.
- 25 card files have no raw file of the same name and could not be checked.
- `cards/raw` equals the cached Scryfall text for all 11,450 cards that could be compared (0 differ).
  That cache dates from 2026-11-23, so later errata would not show.

This shows the comments hold the right text. It does not show that each comment stands above the right code; reading
samples in 5 found a few abilities whose block also held another ability's code.

## 2. Pairs and trust tiers (MEASURED)

| Tier | Cards | Sentences | Abilities | with a form of their own | one sentence, own form | keywords | abilities from drafter-written cards |
|---|---:|---:|---:|---:|---:|---:|---:|
| T1 | 3,268 | 7,849 | 6,460 | 6,063 | 5,100 | 1,687 | 278 |
| T2 | 7,166 | 15,232 | 13,461 | 12,825 | 11,495 | 4,726 | 4,550 |
| T3 | 1,047 | 2,909 | 2,178 | 2,047 | 1,548 | 524 | 36 |

`out/pairs.jsonl` has one row per sentence. **The comments align abilities, not sentences**: when an ability has several
sentences, its rows share one form. Only "one sentence, own form" rows are true sentence→form pairs.

Alignment failures, over 22,215 forms in 20,857 blocks:

- forms with no comment above them: 59
- comments with no form below them: 1
- one ability written as several forms: 377; these are kept as one pair
- several abilities above one form: 326, and above several forms: 219; these can't be separated, so they are
  left out of 5 and 6

**How tiers were assigned.** Only rows at the card's current hash count for T1. At that hash, an unfavourable or undecided
row outweighs a favourable one. T3 consists of: T3: stale or unrecorded hash 664; T3: undecided at the current hash 332; T3: unfavourable at the current hash 51.

**T1 is weaker than it sounds.** 1,415 of its 3,268 cards have only a scenario, which tests the behaviour someone
chose to test, not every sentence of the card.

## 3. Sentence skeletons (MEASURED)

Number of skeletons needed to cover each share of the 25,990 converted sentences:

| Abstraction | Skeletons | 50% | 80% | 90% | 95% | Skeletons seen once | Sentences in those |
|---|---:|---:|---:|---:|---:|---:|---:|
| ~ only | 12,567 | 877 | 7,369 | 9,968 | 11,268 | 84% | 41% |
| + numbers, X, mana, P/T | 10,939 | 398 | 5,741 | 8,340 | 9,640 | 84% | 35% |
| + colors, subtypes, counter kinds, named cards | 10,453 | 368 | 5,255 | 7,854 | 9,154 | 83% | 33% |
| + card types | 10,262 | 350 | 5,064 | 7,663 | 8,963 | 83% | 33% |
| + keywords inside sentences | 9,919 | 286 | 4,721 | 7,320 | 8,620 | 83% | 31% |

I stopped at card types, the last placeholder you asked for. The extra row with keywords shows that more abstraction still
moves the numbers a little, but the tail stays.

With keyword lines left out, 50 / 80 / 95% need 1,092 / 6,265 / 9,123 skeletons. Split into rough clauses, they need 108 / 1,969 / 6,743.

## 4. Coverage of unconverted cards (MEASURED)

| Cards | every sentence matched | 1 unmatched | 2 | 3+ | non-keyword sentences matched | every whole ability matched | every clause matched |
|---|---:|---:|---:|---:|---:|---:|---:|
| No known gap (17,874), T1 | **9.1%** | 59% | 24% | 8% | 29% | 5.8% | 24.0% |
| No known gap (17,874), T1+T2 | **16.1%** | 58% | 19% | 7% | 37% | 11.2% | 34.3% |
| Known gap (2,708), T1 | **0.6%** | 33% | 36% | 30% | 23% | 0.5% | 1.4% |
| Known gap (2,708), T1+T2 | **0.7%** | 37% | 36% | 26% | 28% | 0.6% | 2.0% |

"Matched" means the skeleton was seen, not that the sentence can be translated. These are ceilings.

How the share of cards with every sentence matched depends on the abstraction:

| Abstraction | No known gap, T1 | No known gap, T1+T2 | Known gap, T1+T2 |
|---|---:|---:|---:|
| ~ only | 2.6% | 5.4% | 0.1% |
| + numbers, X, mana, P/T | 6.4% | 11.9% | 0.3% |
| + colors, subtypes, counter kinds, named cards | 8.1% | 14.5% | 0.7% |
| + card types | 9.1% | 16.1% | 0.7% |
| + keywords inside sentences | 10.8% | 18.0% | 0.8% |

- **One sentence is often all that is missing.** 58% of the cards without a known gap have exactly one unmatched
  sentence under T1+T2.
- **The remaining cards are biased towards new text.** The drafter already converted cards made only of known lines. Adding
  its 2,893 cards back to the pool would give about 28% instead of 16.1% (INFERRED: it assumes all of them
  would match).

**Productions needed** for the non-keyword text of both groups:

| Unit | Uses | Distinct skeletons | 50% | 80% | 95% | uses not in T1+T2 |
|---|---:|---:|---:|---:|---:|---:|
| whole sentences | 39,839 | 22,939 | 3,356 | 14,972 | 20,948 | 64% |
| clauses (rough split) | 67,794 | 18,638 | 201 | 5,080 | 15,249 | 32% |

These count distinct patterns. They are an upper bound for a compositional grammar, whose rules combine, and not an estimate
of its size. The clause split is a rough pattern match, not a parser.

## 5. Cluster consistency

**MEASURED.** A cluster is every ability with the same skeleton and a form of its own; keyword lines are left out. Two forms
agree if their tokens match after renaming bindings, or if filling one with the other's slot values compiles to the same
normalized IR.

| Members | Clusters | Abilities | Consistent clusters | weighted by abilities | abilities on the main form | pure substitution |
|---|---:|---:|---:|---:|---:|---:|
| all, keywords aside | 1,064 | 6,743 | 94.9% | 86.7% | 98.9% | 92.3% |
| T1 | 321 | 1,241 | 94.4% | 95.6% | 98.3% | 91.3% |
| T2 | 649 | 4,425 | 96.9% | 96.2% | 99.3% | 94.0% |
| T3 | 74 | 281 | 93.2% | 82.2% | 98.2% | 87.8% |
| T1+T2 | 972 | 6,203 | 95.7% | 94.8% | 99.0% | 93.0% |
| T2, drafter-written left out | 395 | 2,030 | 94.9% | 94.9% | 99.0% | 90.1% |
| all, drafter-written left out | 830 | 4,117 | 93.5% | 82.6% | 98.4% | 90.1% |
| all, keywords aside (same text, level 0) | 1,056 | 5,567 | 97.9% | 92.5% | 99.5% | 97.2% |

25% of all cards were written by the drafter, which copies code from other cards. They agree by construction, so the
rows without them are the fairer ones. The difference is small.

**Calibration, MEASURED (read).** I read all 54 disagreeing clusters, comparing the main form with one random other
member. Labels are in `labels.tsv`.

- Equivalent: 45 (notation 29, context 7, lexicon 5, alignment 4).
- Really different: 5.
- Can't tell: 4.

So at least 83% of structural disagreements are false positives, and 0.5%–0.8% of all 1,064 clusters have
members that differ in meaning. "Context" matters for the design: the same sentence needs different code depending on the
rest of the card, for example when another ability refers to the cards it exiled.

Your suggested reference set points the same way but lower. Among blind comparisons that differed and were judged, 62 of 143
cards (43%) were equivalent. That population is different: two independent conversions of whole, harder cards.

**Clusters to review.** These were not labelled equivalent. None has been confirmed as a card error.

| Skeleton | Label | Why | Off the main form |
|---|---|---|---|
| `<mana>, {t}: add <mana>, <mana>, or <mana>` | different | coarse | Crypt of the Eternals |
| `<mana>, {t}: target player mills <n> cards` | different | behaviour | Merfolk Mesmerist; Vedalken Entrancer |
| `draw <n> cards, then discard <n> cards` | different | behaviour | Careful Study |
| `draw <n> cards, then discard a card` | different | behaviour | Pull from Tomorrow |
| `look at the top <n> cards of your library. put <n> of them into your hand and the rest on the bottom of your l` | cant-tell | behaviour | Impulse; Stock Up |
| `target player discards <n> cards` | different | behaviour | Mind Rake |
| `when enchanted <type> dies, return that card to its owner's hand` | cant-tell | behaviour | Wind Zendikon |
| `when you cast ~, copy it for each time you've cast your commander from the command zone this game` | cant-tell | behaviour | Hatut Zeraze Strike Force |
| `whenever a <sub> you control is dealt damage, it deals that much damage to any target that isn't a <sub>` | cant-tell | behaviour | Wrathful Raptors |

### T2 noise

- **Best estimate: about 1% of cards, interval 0.2–5.4%.** On 2026-12-02 the project converted 100 random cards blind, drawn
  from those with no blind or scenario check, and judged every difference: 1 existing card was wrong
  (`docs/reports/2026-12-02-step-5-baseline.md`). The corpus has grown since, mostly through checked batches.
- **Clustering finds almost nothing more.** Of 1,634 T2 abilities whose skeleton T1 also has (drafter-written
  cards left out), 39 (2.4%) match no T1 form. I read all of them and found no error: they are notation, or T1 having a single example
  to compare with. They are in `out/suspect-clusters.tsv` (25 skeletons).
- This check can't see errors in text that T1 never has, which is where errors are more likely.

## 6. Slot substitution (MEASURED)

A cluster is a **free production** when it has one form, every literal in the form is a constant or a slot of the sentence,
and no varying slot is ignored.

- 1,122 free productions, 982 of them not keywords. 675 have three or more members, and only
  455 were seen with a slot that varies; the rest are fixed phrases.
- Clusters that fail: several structures: 54, a literal that is no slot: 28.

Coverage of the unconverted cards using free productions only:

| Cards | abilities covered | keywords aside | whole cards | whole cards if once-seen skeletons worked too |
|---|---:|---:|---:|---:|
| No known gap, T1 | 28.6% | 10.7% | **2.0%** | 4.9% |
| Known gap, T1 | 23.4% | 9.4% | **0.2%** | 0.4% |
| No known gap, T1+T2 | 32.4% | 14.7% | **4.5%** | 9.2% |
| Known gap, T1+T2 | 25.9% | 12.4% | **0.4%** | 0.5% |

The gap to measurement 4 has two causes: an ability needs all its sentences matched together, and a skeleton seen once can't
be checked.

## 7. Reference resolution

**MEASURED.** Classes are found with text patterns and overlap. An ability is counted under every class it matches.

| Class | Converted | Unconverted | Resolved by (share of abilities) | Distinct combinations | Repeated clusters with one resolution | Abilities seen once |
|---|---:|---:|---|---:|---:|---:|
| back-reference to an object (it, that creature, them) | 24.4% | 29.0% | target 33%, choose 22%, none (this, you, it only) 20%, pattern name 19% | 223 | 99% of 234 | 73% |
| back-reference to a player (they, that player) | 5.9% | 7.5% | target 34%, choose 33%, pattern name 26%, loop 26% | 117 | 95% of 39 | 87% |
| "this way" | 1.6% | 2.8% | as 60%, target 38%, choose 36%, let 33% | 79 | 100% of 5 | 95% |
| earlier choice (chosen, the other) | 1.9% | 2.8% | choose 54%, let 51%, chosen 27%, as 22% | 54 | 100% of 12 | 84% |
| value of an earlier step (that much, that many, equal to) | 7.0% | 8.0% | target 32%, pattern name 31%, let 26%, none (this, you, it only) 19% | 96 | 100% of 40 | 87% |
| outcome of an earlier step (if you do, when you do) | 3.0% | 3.8% | as 77%, choose 30%, target 24%, delayed 16% | 79 | 100% of 17 | 77% |
| delayed trigger (next end step, when … this turn) | 1.2% | 1.8% | delayed 96%, as 61%, target 42%, pattern name 30% | 49 | 100% of 6 | 89% |
| object that changed zone | 2.2% | 2.0% | as 46%, pattern name 39%, target 39%, new-object 26% | 85 | 100% of 22 | 78% |
| linked ability | 1.6% | 2.0% | linked 43%, chosen 32%, target 30%, as 20% | 63 | 100% of 15 | 72% |
| iteration (for each, each of) | 7.1% | 8.3% | loop 50%, none (this, you, it only) 28%, choose 19%, as 16% | 91 | 99% of 73 | 78% |

62% of converted and 55% of unconverted non-keyword abilities match no class.

- **Where text repeats, the resolution is the same** in nearly every cluster. No class is inconsistent in its repeated text.
- **That does not settle the question.** Most abilities with a reference have a skeleton seen once, so there is nothing to
  compare. The many distinct combinations show how varied the solutions are.
- Least supported, with six repeated clusters or fewer among hundreds of uses: "this way" and delayed triggers.

**MEASURED (read).** I read 40 random abilities with an object back-reference (`out/m7-sample.txt`, labels in
`reference-labels.tsv`):

| What the resolution needs | Of 40 | 95% interval |
|---|---:|---|
| The reference is the card itself | 18 | 30.7–60.2% |
| Reuse of a name already bound (target, event object, search result, enchanted object) | 9 | 12.3–37.5% |
| Nothing: no object, or a relation inside one phrase | 3 | 2.6–19.9% |
| Analysis beyond the phrase | 10 | 14.2–40.2% |

The last group needed one of these:

- saving a value before the object leaves ("Destroy target creature. Its controller …" needs the controller first);
- following an object to its new zone ("exile …, then return it");
- merging a later sentence into an earlier form ("It has …" after a token);
- turning "it" into a loop or a condition.

These look like general rules over zone changes and sentence order, not per-phrase choices (INFERRED from 10 cases).

## 8. The template drafter (MEASURED)

`scripts/template-cards.py` wrote 2,893 cards in five commits: `6b0063e8`, `213aa1ca`, `009801b1`, `1b9b7005` and
`c8793aad`. The last commit also covers other work, so a few of its 197 cards may be by hand.

| Written by | Cards | T1 | T2 | T3 | blind verdicts | found wrong | 95% interval | `differs`, not judged |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| the drafter | 2,893 | 169 | 2,703 | 21 | 90 | 0 (0.0%) | 0.0–4.1% | 0 |
| agents | 8,588 | 3,099 | 4,463 | 1,026 | 1,240 | 54 (4.4%) | 3.4–5.6% | 401 |

- **No drafted card was found wrong in a blind check**, against a few percent for agents. The comparison favours the drafter:
  its cards are simpler, and agent cards were sometimes picked because they looked risky.
- The audit rows include 5 of 10 drafted cards found wrong. Audits target suspected cards, so this is not a rate.
- An agent-written card that `differs` and was never judged is not counted as wrong, so the agent rate is uncertain.

**How it matches.** It takes a whole ability and removes reminder text and the card's own name. It then looks for:

1. a keyword from a fixed list;
2. the same text in a converted card. Drafts require two cards, all with the same code;
3. the same text with different numbers, mana or colors, seen in at least three cards that one template reproduces.

It now knows 9,470 ability texts and 113 such templates.

**What it can't handle:** a new sentence, or a new combination of known ones; varying types, subtypes or counter kinds;
abilities linked to another ability; cards with several faces; power or toughness that is not a number.

**The baseline to beat:** on today's cards without a known gap it could write 1.9% whole and fill in 27% of
their abilities, keywords included.

## 9. Integration points

From reading the code (MEASURED), with the consequences INFERRED.

**A `hole` form**
- The compiler needs a form and an IR ability kind for it, with the kind of hole (grammar or vocabulary) and the sentence. A
  new IR variant must also be handled by the normal form and the card hash.
- `gate()` (`crates/tcg-kernel/src/db.rs:601`) returns a reason string for an unsupported card. A hole fits there, and
  `tcg check` would print `gated: …` and exit with failure. Holes nested in an ability or a token need the check as well.
- **The commit gate would not stop it.** `tcg verify gate` accepts the result `refused`, provided the row is recorded.
- **`scripts/corpus.py` counts any `.card` file as played**, so a card with a hole in `cards/oracle` would inflate coverage,
  and the drafter would learn from it. Compiler output with holes is safer outside `cards/oracle`.
- A vocabulary gap can name its row in `cards/gaps.tsv`. A grammar gap has no equivalent there.

**The compiler as a blind converter**
- `census-blind.py --compare` already reads any folder of `.card` files. It uses `tcg ir`, not the capability gate, so a card
  with a hole would be recorded as `differs` instead of "not converted".
- The record has no column for the converter. `batch` or `ref` could carry it, along with the compiler's version.
- **The evaluation must leave the card out.** A compiler that mined a card's own code is not blind to it.
  `scripts/blind-workspace.py` already removes the sample from a separate worktree; mining would have to run there.

**Pinning the Scryfall snapshot per raw file**
- `scripts/scryfall_bulk.py` already has the snapshot's timestamp, in the cached file's name. `raw_text` in
  `scripts/scryfall-import.py` would have to write it.
- Existing files have no recorded snapshot. Since they all equal the cached text, they could be stamped with that one.
- The raw parser looks fields up by name, so an extra line should not break it.

**Resolving `(name "…")`**
- 80 uses, 66 distinct names. 62 are cards in scope; the other 4 look like token names.
- A compile-time check that the name exists is possible, with a list of token names.
- The comparison has to stay by name: tokens have no oracle id, and the rule compares names, not cards.

## Design risks, ranked

1. **Reference resolution (R2).** It affects about a quarter of non-keyword abilities, and 10 of the 40 read needed
   analysis across sentences and zone changes. Repeated text gives no evidence for the rest. It is workable only if handled by
   rules over meaning; a table from phrase to binding form would not generalize.
2. **The long tail of sentences.** Whole-sentence productions stop paying off early. Everything depends on a grammar that
   composes, and this report does not test one.
3. **Alignment is per ability.** Mined pairs do not say which part of the code a sentence, or a phrase, became. A compositional
   grammar needs that finer alignment.
4. **Context.** The same sentence can need different code because of another ability or the card's type. A sentence-by-sentence
   translator can't see this.
5. **Circular evidence.** 38% of T2 cards came from the drafter. Agreement among them is not independent confirmation.
6. **Lexical exceptions.** Treasure and Food have their own verbs; `colorless` is not written like a color. These are few, but
   each needs an entry.

## First milestones

The thresholds are proposals for you to set.

1. **Evaluation first.** Run the existing drafter through the blind comparison as a converter, with each sampled card left out.
   *Done when* 100 random converted cards are scored as equal, differs or not converted, and the result repeats exactly.
2. **Free productions as a compiler, with both kinds of hole.** *Done when* it beats the drafter on cards without a known gap
   (1.9% whole, 27% of abilities), with no more than 1 wrong in 100 blind-judged cards.
3. **Composition test, before any broad grammar work.** Write clause-level rules for triggers, costs, conditions and durations.
   *Done when* they translate at least half of the abilities whose clauses are all known but whose whole skeleton is not, on
   cards they were not written from. If they don't, stop and reconsider.
4. **Reference rules.** Cover the card itself, bound names, values saved before a zone change, and objects followed after one.
   *Done when* they give the same IR as the card for 90% of 100 random T1 abilities with a back-reference, with each difference judged.

## Where the prompt was wrong, and what I did

- **Paths.** The prompt says `analysis/`. You had already asked for analysis to live under `docs/`, so everything is in
  `docs/analysis/compiler-readiness/`.
- **Comments are not the weak point.** They match almost perfectly; the weak point is that they align abilities, not sentences.
  Measurements 5 and 6 therefore use abilities.
- **The reader's attachment has no command.** It is a library function, so I wrote a small Rust helper (`extract/`) that calls it
  with the project's own hash and normal form. It is its own workspace, and builds into the git-ignored `target/`.
- **`tcg fmt` does not help compare forms.** It only changes layout. I used tokens and normalized IR.
- **`--normal` was not enough alone.** It compares whole cards, so each form was compiled alone under its card's header.
  42 forms don't compile that way and are left out.
- **T1 and T2 are not two clean groups.** 43% of T1 cards have only a scenario behind them, and T2 is partly the drafter's
  copies.
- **The unconverted cards are not a random sample.** The drafter already removed the easy ones.

## Skipped or cut short

- **Phrase-level coverage.** I stopped at a rough clause split. Measuring a real grammar means writing part of one.
- **Reference classes** were read for one class (40 abilities). I would read 40 for each, starting with "this way" and delayed
  triggers.
- **One reader.** Labels were not checked by a second person or agent, and each cluster was judged on one pair of members.
- **The 54 disagreeing clusters** were not checked against the rules or the engine.
- **Grammar gaps and vocabulary gaps were not separated** among unmatched sentences. That needs a parser; `cards/gaps.tsv` covers
  only known vocabulary gaps.

## INFERRED

- A compiler limited to mined sentences would do little more than the drafter. The measured step is from 1.9% to
  4.5% of cards without a known gap.
- Its larger use may be drafts with holes: many cards are one sentence short, and the drafter already fills in part of the rest.
- The consistency of existing cards makes them a good differential check for a new compiler, even at T2.
- The distance between the clause ceiling (34%) and the sentence ceiling (16.1%) suggests that composition helps
  substantially. It doesn't show that the composed code would be right.
- Structural comparison over-reports differences. Comparing compiler output with existing cards will need a reviewer, or more
  normalization, for most of what it flags.
