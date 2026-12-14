# Readiness for an Oracle → card-source compiler

2026-12-10, at commit `{{commit}}`. Regenerate with `docs/analysis/compiler-readiness/run.sh`. It fills the numbers of
`REPORT.template.md`; the prose, and the few numbers quoted from older reports, are written by hand.

**MEASURED** means a script here computes it. **MEASURED (read)** means Claude read and classified a stated sample; the
labels are judgement. **INFERRED** means neither. Percentages without an interval are counts over the whole corpus, so
they have no sampling error; their uncertainty is in the method, and is stated.

## Answer

The data to mine is in good order: comments match Oracle text, and repeated abilities are written consistently. **But a
compiler that mines sentence patterns and fills in their slots would convert about {{m6_cards}} of the cards that have no
known gap.** Even if every matched sentence could be translated, the ceiling is {{m4_t12}}. Most Oracle sentences are
nearly unique: {{need_single}} of the sentence skeletons the unconverted cards need occur only once among them.

So the proposal holds only if the compiler has a real grammar that composes sentences from smaller parts. Splitting
sentences into rough clauses already doubles the ceiling, to {{m4_clause}}. How far a real grammar gets is not measured here.

## Verdicts

| # | Measurement | Verdict | Why |
|---|---|---|---|
| 1 | Comment integrity | **READY** | {{m1_line}} of Oracle lines are in the comments word for word |
| 2 | Pairs and trust tiers | **READY** | {{m2_own}} of abilities have a form of their own; alignment is per ability, not per sentence |
| 3 | Sentence skeletons | **GAP** | A few hundred cover half of the sentences, but the tail does not flatten |
| 4 | Coverage of unconverted cards | **BLOCKER** for whole-sentence productions | {{m4_t1}} of cards with T1, {{m4_t12}} with T1+T2 |
| 5 | Cluster consistency | **READY** | {{m5_c}} of clusters have one form; at least {{m5_fp}} of the rest are only notation |
| 6 | Slot substitution | **GAP** | Works in {{m6_rate}} of clusters, but reaches {{m6_ab}} of non-keyword abilities |
| 7 | Reference resolution (R2) | **GAP**, the main design risk | Consistent where text repeats; most text with references does not repeat |
| 8 | Drafter baseline | **READY** | Measured: {{m8_whole}} of cards whole, no error in its blind checks |
| 9 | Integration points | **GAP** | Small changes, but a card with a hole would be counted as played today |

## Key numbers

| | |
|---|---|
| Cards whose comments hold all their Oracle text | {{m1_full}} of {{m1_n}} |
| Sentences in pairs | {{m2_sent}} |
| Skeletons for 50 / 80 / 95% of converted sentences, keywords aside | {{m3_body}} |
| Unconverted cards (no known gap) with every sentence matched | T1 {{m4_t1}}, T1+T2 {{m4_t12}} |
| Unconverted cards (known gap) with every sentence matched | T1 {{m4_gap1}}, T1+T2 {{m4_gap}} |
| Consistent clusters | T1 {{m5_t1}}, T2 {{m5_t2}}, T3 {{m5_t3}} |
| False positives among structural disagreements | {{m5_fp}}, up to {{m5_fp_hi}} if the unclear ones are equivalent |
| Clusters with really different meanings | {{m5_real}} |
| Free productions | {{m6_all}}, of which {{m6_body}} are not keywords |
| Unconverted cards (no known gap) they cover | T1 {{m6_cards1}}, T1+T2 {{m6_cards}} |
| Skeletons for 50 / 80 / 95% of unconverted sentences | {{need_s}} as whole sentences; {{need_c}} as clauses |
| T2 noise | about 1 card in 100 wrong ({{t2_ci}}) |

## 1. Comment integrity (MEASURED)

For each card, the comments and the `cards/raw` text were compared with reminder text and line breaks removed.

- {{m1_exact}} cards match exactly. {{m1_notes}} more hold the full Oracle text plus other text, such as notes.
- {{m1_bad}} cards miss something: {{m1_missing}} lines of {{m1_lines}} ({{m1_classes}}). The missing ones are mostly
  keyword lines or modes left out of the comments. "Punctuation" is a minus sign typed as a hyphen.
- No stale errata, paraphrase, or split or merged sentence was found.
- {{m1_noraw}} card files have no raw file of the same name and could not be checked.
- `cards/raw` equals the cached Scryfall text for all {{m1_store}} cards that could be compared ({{m1_store_diff}} differ).
  That cache dates from 2026-11-23, so later errata would not show.

This shows the comments hold the right text. It does not show that each comment stands above the right code; reading
samples in 5 found a few abilities whose block also held another ability's code.

## 2. Pairs and trust tiers (MEASURED)

{{m2_table}}

`out/pairs.jsonl` has one row per sentence. **The comments align abilities, not sentences**: when an ability has several
sentences, its rows share one form. Only "one sentence, own form" rows are true sentence→form pairs.

Alignment failures, over {{m2_forms}} forms in {{m2_blocks}} blocks:

- forms with no comment above them: {{m2_orphans}}
- comments with no form below them: {{m2_dangling}}
- one ability written as several forms: {{m2_one_n}}; these are kept as one pair
- several abilities above one form: {{m2_n1}}, and above several forms: {{m2_nn}}; these can't be separated, so they are
  left out of 5 and 6

**How tiers were assigned.** Only rows at the card's current hash count for T1. At that hash, an unfavourable or undecided
row outweighs a favourable one. T3 consists of: {{m2_why}}.

**T1 is weaker than it sounds.** {{m2_scen}} of its {{m2_t1}} cards have only a scenario, which tests the behaviour someone
chose to test, not every sentence of the card.

## 3. Sentence skeletons (MEASURED)

Number of skeletons needed to cover each share of the {{m2_sent}} converted sentences:

{{m3_table}}

I stopped at card types, the last placeholder you asked for. The extra row with keywords shows that more abstraction still
moves the numbers a little, but the tail stays.

With keyword lines left out, 50 / 80 / 95% need {{m3_body}} skeletons. Split into rough clauses, they need {{m3_clause}}.

## 4. Coverage of unconverted cards (MEASURED)

{{m4_table}}

"Matched" means the skeleton was seen, not that the sentence can be translated. These are ceilings.

How the share of cards with every sentence matched depends on the abstraction:

{{m4_levels}}

- **One sentence is often all that is missing.** {{m4_one}} of the cards without a known gap have exactly one unmatched
  sentence under T1+T2.
- **The remaining cards are biased towards new text.** The drafter already converted cards made only of known lines. Adding
  its {{m8_n}} cards back to the pool would give about {{m4_back}} instead of {{m4_t12}} (INFERRED: it assumes all of them
  would match).

**Productions needed** for the non-keyword text of both groups:

{{need_table}}

These count distinct patterns. They are an upper bound for a compositional grammar, whose rules combine, and not an estimate
of its size. The clause split is a rough pattern match, not a parser.

## 5. Cluster consistency

**MEASURED.** A cluster is every ability with the same skeleton and a form of its own; keyword lines are left out. Two forms
agree if their tokens match after renaming bindings, or if filling one with the other's slot values compiles to the same
normalized IR.

{{m5_table}}

{{m8_share}} of all cards were written by the drafter, which copies code from other cards. They agree by construction, so the
rows without them are the fairer ones. The difference is small.

**Calibration, MEASURED (read).** I read all {{m5_dis}} disagreeing clusters, comparing the main form with one random other
member. Labels are in `labels.tsv`.

- Equivalent: {{m5_eq}} ({{m5_why}}).
- Really different: {{m5_diff}}.
- Can't tell: {{m5_ct}}.

So at least {{m5_fp}} of structural disagreements are false positives, and {{m5_real}} of all {{m5_clusters}} clusters have
members that differ in meaning. "Context" matters for the design: the same sentence needs different code depending on the
rest of the card, for example when another ability refers to the cards it exiled.

Your suggested reference set points the same way but lower. Among blind comparisons that differed and were judged, 62 of 143
cards (43%) were equivalent. That population is different: two independent conversions of whole, harder cards.

**Clusters to review.** These were not labelled equivalent. None has been confirmed as a card error.

{{m5_review}}

### T2 noise

- **Best estimate: about 1% of cards, interval {{t2_ci}}.** On 2026-12-02 the project converted 100 random cards blind, drawn
  from those with no blind or scenario check, and judged every difference: 1 existing card was wrong
  (`docs/reports/2026-12-02-step-5-baseline.md`). The corpus has grown since, mostly through checked batches.
- **Clustering finds almost nothing more.** Of {{t2_tested}} T2 abilities whose skeleton T1 also has (drafter-written
  cards left out), {{t2_dis}} ({{t2_rate}}) match no T1 form. I read all of them and found no error: they are notation, or T1 having a single example
  to compare with. They are in `out/suspect-clusters.tsv` ({{t2_sk}} skeletons).
- This check can't see errors in text that T1 never has, which is where errors are more likely.

## 6. Slot substitution (MEASURED)

A cluster is a **free production** when it has one form, every literal in the form is a constant or a slot of the sentence,
and no varying slot is ignored.

- {{m6_all}} free productions, {{m6_body}} of them not keywords. {{m6_three}} have three or more members, and only
  {{m6_vary}} were seen with a slot that varies; the rest are fixed phrases.
- Clusters that fail: {{m6_notfree}}.

Coverage of the unconverted cards using free productions only:

{{m6_table}}

The gap to measurement 4 has two causes: an ability needs all its sentences matched together, and a skeleton seen once can't
be checked.

## 7. Reference resolution

**MEASURED.** Classes are found with text patterns and overlap. An ability is counted under every class it matches.

{{m7_table}}

{{m7_none}} of converted and {{m7_none_un}} of unconverted non-keyword abilities match no class.

- **Where text repeats, the resolution is the same** in nearly every cluster. No class is inconsistent in its repeated text.
- **That does not settle the question.** Most abilities with a reference have a skeleton seen once, so there is nothing to
  compare. The many distinct combinations show how varied the solutions are.
- Least supported, with six repeated clusters or fewer among hundreds of uses: "this way" and delayed triggers.

**MEASURED (read).** I read 40 random abilities with an object back-reference (`out/m7-sample.txt`, labels in
`reference-labels.tsv`):

| What the resolution needs | Of 40 | 95% interval |
|---|---:|---|
| The reference is the card itself | {{m7_self}} | {{m7_self_ci}} |
| Reuse of a name already bound (target, event object, search result, enchanted object) | {{m7_bound}} | {{m7_bound_ci}} |
| Nothing: no object, or a relation inside one phrase | {{m7_local}} | {{m7_local_ci}} |
| Analysis beyond the phrase | {{m7_beyond}} | {{m7_beyond_ci}} |

The last group needed one of these:

- saving a value before the object leaves ("Destroy target creature. Its controller …" needs the controller first);
- following an object to its new zone ("exile …, then return it");
- merging a later sentence into an earlier form ("It has …" after a token);
- turning "it" into a loop or a condition.

These look like general rules over zone changes and sentence order, not per-phrase choices (INFERRED from {{m7_beyond}} cases).

## 8. The template drafter (MEASURED)

`scripts/template-cards.py` wrote {{m8_n}} cards in five commits: `6b0063e8`, `213aa1ca`, `009801b1`, `1b9b7005` and
`c8793aad`. The last commit also covers other work, so a few of its 197 cards may be by hand.

{{m8_table}}

- **No drafted card was found wrong in a blind check**, against a few percent for agents. The comparison favours the drafter:
  its cards are simpler, and agent cards were sometimes picked because they looked risky.
- The audit rows include {{m8_audit}} drafted cards found wrong. Audits target suspected cards, so this is not a rate.
- An agent-written card that `differs` and was never judged is not counted as wrong, so the agent rate is uncertain.

**How it matches.** It takes a whole ability and removes reminder text and the card's own name. It then looks for:

1. a keyword from a fixed list;
2. the same text in a converted card. Drafts require two cards, all with the same code;
3. the same text with different numbers, mana or colors, seen in at least three cards that one template reproduces.

It now knows {{m8_learned}} ability texts and {{m8_shapes}} such templates.

**What it can't handle:** a new sentence, or a new combination of known ones; varying types, subtypes or counter kinds;
abilities linked to another ability; cards with several faces; power or toughness that is not a number.

**The baseline to beat:** on today's cards without a known gap it could write {{m8_whole}} whole and fill in {{m8_fill}} of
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
- {{m9_uses}} uses, {{m9_names}} distinct names. {{m9_known}} are cards in scope; the other {{m9_other}} look like token names.
- A compile-time check that the name exists is possible, with a list of token names.
- The comparison has to stay by name: tokens have no oracle id, and the rule compares names, not cards.

## Design risks, ranked

1. **Reference resolution (R2).** It affects about a quarter of non-keyword abilities, and {{m7_beyond}} of the 40 read needed
   analysis across sentences and zone changes. Repeated text gives no evidence for the rest. It is workable only if handled by
   rules over meaning; a table from phrase to binding form would not generalize.
2. **The long tail of sentences.** Whole-sentence productions stop paying off early. Everything depends on a grammar that
   composes, and this report does not test one.
3. **Alignment is per ability.** Mined pairs do not say which part of the code a sentence, or a phrase, became. A compositional
   grammar needs that finer alignment.
4. **Context.** The same sentence can need different code because of another ability or the card's type. A sentence-by-sentence
   translator can't see this.
5. **Circular evidence.** {{m8_t2}} of T2 cards came from the drafter. Agreement among them is not independent confirmation.
6. **Lexical exceptions.** Treasure and Food have their own verbs; `colorless` is not written like a color. These are few, but
   each needs an entry.

## First milestones

The thresholds are proposals for you to set.

1. **Evaluation first.** Run the existing drafter through the blind comparison as a converter, with each sampled card left out.
   *Done when* 100 random converted cards are scored as equal, differs or not converted, and the result repeats exactly.
2. **Free productions as a compiler, with both kinds of hole.** *Done when* it beats the drafter on cards without a known gap
   ({{m8_whole}} whole, {{m8_fill}} of abilities), with no more than 1 wrong in 100 blind-judged cards.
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
  {{m2_alone}} forms don't compile that way and are left out.
- **T1 and T2 are not two clean groups.** {{m2_scen_pc}} of T1 cards have only a scenario behind them, and T2 is partly the drafter's
  copies.
- **The unconverted cards are not a random sample.** The drafter already removed the easy ones.

## Skipped or cut short

- **Phrase-level coverage.** I stopped at a rough clause split. Measuring a real grammar means writing part of one.
- **Reference classes** were read for one class (40 abilities). I would read 40 for each, starting with "this way" and delayed
  triggers.
- **One reader.** Labels were not checked by a second person or agent, and each cluster was judged on one pair of members.
- **The {{m5_dis}} disagreeing clusters** were not checked against the rules or the engine.
- **Grammar gaps and vocabulary gaps were not separated** among unmatched sentences. That needs a parser; `cards/gaps.tsv` covers
  only known vocabulary gaps.

## INFERRED

- A compiler limited to mined sentences would do little more than the drafter. The measured step is from {{m8_whole}} to
  {{m6_cards}} of cards without a known gap.
- Its larger use may be drafts with holes: many cards are one sentence short, and the drafter already fills in part of the rest.
- The consistency of existing cards makes them a good differential check for a new compiler, even at T2.
- The distance between the clause ceiling ({{m4_clause}}) and the sentence ceiling ({{m4_t12}}) suggests that composition helps
  substantially. It doesn't show that the composed code would be right.
- Structural comparison over-reports differences. Comparing compiler output with existing cards will need a reviewer, or more
  normalization, for most of what it flags.
