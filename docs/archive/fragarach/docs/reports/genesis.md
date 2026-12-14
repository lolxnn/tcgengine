# Genesis report

2026-12-10. Steps 0 to 5 are done. Claims are tagged MEASURED (a number or fact produced by a command in this repository or observed in this session) or INFERRED (a judgment).

## Result

- The seed grammar parses 67.2% of held-out in-scope sentences, and 66.3% come back word for word. Training gives 67.6% and 66.6%. MEASURED
- On held-out sentences whose slot pattern never occurs in training, it parses 35.8%. MEASURED. So composition reaches unseen wording, but well below the rate on known patterns (77.9%). INFERRED
- "In scope" leaves out sentences with back-references, about a third. Over all sentences the held-out parse rate is 44.4%. MEASURED
- Every parsed sentence has exactly one tree. MEASURED. This is partly by design: where English is ambiguous about scope, the grammar admits only one reading. INFERRED
- The exported abstract syntax compiles in Haskell, and all 11,417 distinct parsed training units survive conversion to typed Haskell values and back. MEASURED

A parse is not proof of a correct reading. I read 22 random training trees of eight or more tokens and judged all 22 correct. MEASURED for the sample only; it cannot exclude an error rate of around 10%. INFERRED

## Step 0: the engine project

Source commit: `e73cabba3fd6ec00a9a1fb33d61bfc396b9ee5d4`. Nothing was written there.

| Taken | Into | How |
| --- | --- | --- |
| `target/scryfall/oracle_cards-20261130220158.jsonl.gz` | `inputs/` (git-ignored) | Whole file |
| `scripts/scryfall_bulk.py` | `vendor/tcgengine/` | Verbatim, with a provenance note |
| `scripts/oracle-analysis.py` | `vendor/tcgengine/` | Verbatim, with a provenance note |
| `docs/analysis/compiler-readiness/text.py` | `vendor/tcgengine/readiness_text.py` | Without the part that reads card-language tokens |
| `scripts/corpus.py` | `vendor/tcgengine/corpus_excerpt.py` | Scope functions only |
| `scripts/template-cards.py` | `vendor/tcgengine/template_cards_excerpt.py` | `split`, `groups`, `normal` only |

The copies are reference material and are not executed. `harness/` contains the adapted code.

Looked at and left:

- `scripts/scryfall-import.py`: it downloads, and writes the engine's own file layout.
- `keyword_classes` in `corpus.py`: it needs the Comprehensive Rules text.
- The `default_cards` and `rulings` bulk files: not needed.
- Directory listings also showed the names of card files. No card file, prelude, engine source or design document was opened.

## Setup

Everything is installed inside the repository (`.toolchain/`, `.venv/`). `toolchain.json` is the version manifest.

| Tool | Version |
| --- | --- |
| Platform | macOS 27.0.1, arm64 |
| GF | 3.12.0 (official package, unpacked locally) |
| GHC / cabal | 9.6.7 / 3.16.1.0, through ghcup 0.2.7.1 |
| Haskell `pgf` | 3.11.0, built from the GF 3.12 source |
| Python / `pgf` | 3.14.10 / 1.1 |

| Path | Content |
| --- | --- |
| `inputs/` | Bulk file (git-ignored), manifest, split |
| `vendor/tcgengine/` | Scripts copied in step 0 |
| `harness/` | Python: split, normalization, census, lexicon, measurement |
| `grammar/` | Hand-written GF |
| `generated/` | Word lists and the GF lexicon |
| `passes/` | Haskell |
| `results/` | Measurements |
| `build/` | Intermediate outputs (git-ignored) |

`./run.sh` regenerates the training results and `./run.sh --final` adds the held-out numbers. Two training runs, the second after deleting the grammar build and the prepared corpus, gave byte-identical outputs. MEASURED

Not tested: `bootstrap.sh` on a clean machine, and `./run.sh --final` as a single command (its held-out step was run directly).

## Pinned inputs and split

- Bulk file: SHA-256 `271340e1bafa65270f7d755a5d3e1b9b0d75ee6e72dcb8994797329cc27df406`.
- Scope: cards legal or restricted in Vintage, 32,495 cards. MEASURED
- Split: a card is held out if `sha256(salt + ":" + oracle_id) mod 100 < 20`. The salt is in `inputs/manifest.json` and the result in `inputs/split.tsv`.
- Sizes: 26,026 training cards and 6,469 held out. MEASURED
- The split is by card, so common sentences occur on both sides: 49.4% of held-out in-scope sentences also occur verbatim in training. MEASURED. The novelty breakdown below corrects for this.
- Type lines and the `keywords` field of all in-scope cards feed the lexicon, including held-out cards. Token type lines also feed the subtypes. Anything found in rules text (counter kinds, keyword arguments, plurals) comes from training cards only.

## Census (training side)

There are 46,934 sentences, plus 12,861 keywords from keyword lines. MEASURED

**Set aside for back-references: 15,891 sentences, 33.9%** (held-out: 3,951, 34.0%). MEASURED. The detector is a word list, strict on purpose: it also sets aside a pronoun whose antecedent is in the same sentence. Two things are exempt: "its owner's hand" and similar, and "it's your turn".

Coverage by number of clause patterns, most frequent first. MEASURED

| Patterns | All clause uses | Uses without back-references |
| --- | --- | --- |
| 10 | 27.7% | 32.9% |
| 50 | 43.2% | 51.9% |
| 100 | 49.8% | 59.7% |
| 200 | 56.5% | 67.2% |
| 500 | 65.4% | 76.2% |
| 1,000 | 71.8% | 82.1% |
| 5,000 | 85.7% | 93.8% |

- Half of all clause uses need 103 patterns; 90% need 8,800. MEASURED
- Of the 17,729 clause patterns, 12,929 occur once. MEASURED
- For whole sentences, half of uses need 2,498 patterns, which is why whole-sentence rules do not scale. MEASURED count, INFERRED conclusion

The clause splitter is rough, so these are estimates of reuse, not of grammar rules needed. `results/clause_patterns.tsv` has the 2,000 most frequent patterns.

## Seed grammar

| Part | Count |
| --- | --- |
| Hand-written categories | 43 |
| Lexical categories | 11 |
| Hand-written functions | 308 |
| Idioms among them | 5, used by 149 training units |
| Generated lexical functions | 920 |

Categories by what they denote:

- **Objects and predicates over them:** `Objects`, `Damageable`, `Kind`, `Noun`, `Typed`, `Types`, `TypeName`, `Attribute`, `Property`.
- **Players:** `Player`.
- **Numbers:** `Amount` (measured), `Count` (counted), `Quantity` (computed), `Signed`, `PT`, `PTChange`.
- **Statements:** `Statement`, `Clause`, `Deed`, `Action`.
- **Costs and mana:** `Cost`, `Costs`, `Mana`, `ManaSymbols`, `Energy`.
- **Conditions and events:** `Condition`, `Event`, `EventPred`, `Trigger`, `Step`, `Phase`, `Whose`.
- **Abilities:** `Ability`, `Keyword`, `Keywords`, `Restriction`, `Choice`, `Choosing`, `Unit`.
- **Others:** `Counter`, `Token`, `Zone`.

Wording differences that one function absorbs:

- "has flying" (static) and "gains flying" (with a duration).
- "until end of turn" and "this turn": the predicate selects the phrase.
- "draw a card" and "you draw a card".
- "instant or sorcery" in the singular, "instants and sorceries" in the plural.

## Measurements

All MEASURED, with grammar `d2c0b5e6…`. The held-out side was measured once, after the grammar was committed (`b37095c`).

| | Training | Held-out |
| --- | --- | --- |
| In-scope sentences | 31,043 | 7,672 |
| At least one parse | 67.6% | 67.2% |
| Round trip | 66.6% | 66.3% |
| Round trip, among parsed | 98.6% | 98.7% |
| Parses per parsed sentence, mean and maximum | 1 and 1 | 1 and 1 |
| Distinct sentences: at least one parse | 54.4% | 57.1% |
| Parsed, over all sentences | 44.7% | 44.4% |
| Keywords: parse and round trip | 97.1% | 96.9% |
| Cards whose every unit round-trips | 32.3% | 33.0% |

Held-out sentences by novelty:

| Group | Sentences | Parsed | Round trip |
| --- | --- | --- | --- |
| Same text occurs in training | 3,790 | 85.9% | 85.7% |
| Same slot pattern, new text | 1,208 | 77.9% | 76.2% |
| Pattern not in training | 2,674 | 35.8% | 34.4% |

How to read them:

- The unit is a sentence, not a card. The whole-card row includes cards with only keywords.
- The round trip is against the normalized tokens, not the printed text. Reminder text, capitals and the choice between a card's name and "this creature" are lost before parsing.
- "One parse" counts distinct trees. The GF runtime sometimes derives the same tree twice.

## Constructions that were awkward or impossible

- **Wording order is not recoverable from meaning.** "As long as C, S" and "S as long as C" are one function, so only one order is rendered. This and similar reorderings cause 177 of the 293 training round-trip misses. MEASURED. Either the tree records emphasis, or the round-trip law holds only up to declared variants.
- **Optional "you"** causes another 87 misses. MEASURED
- **Articles before numerals.** GF selects "a" or "an" from the next token, but cannot see inside a number literal, so "an 8/8" renders as "a 8/8" (28 misses). MEASURED
- **One and "a".** GF cannot test the value of an integer, so `Single` ("a card") and the literal 1 are unrelated terms with the same meaning.
- **"Dies" and "is put into a graveyard from the battlefield"** mean the same for creatures, but the choice depends on the card's type, outside the sentence. The second wording is left unparsed.
- **Elided arguments.** An argument that adds no words disappears from the parse and leaves a hole. Giving it an explicit empty field fixes it. This happened three times. The measurement now counts holes (0).
- **Lists of three or more** need a function per length to stay unambiguous.
- **Scope is fixed by fiat.** "Nontoken artifact or creature" always takes "nontoken" over both.

Not attempted, among the frequent failures:

- Restrictions on how mana may be spent, and emblems.
- "~ or another creature" as a joint subject.
- Relative clauses ("a spell that targets ~").
- Damage or counters divided among targets.
- "For each" after most verbs.
- Level-up, class and die-roll table lines.

## Where the prompt was wrong, and what I did

- **`docs/` and the prompt text arrived late.** Work started once both were there.
- **No separate paper filter.** The engine project filters by paper printings with a second bulk file. I used Vintage legality alone.
- **Scripts were entangled with the card language.** I took excerpts of three instead of whole files.
- **`-optimize-pgf` breaks parsing.** With it, GF 3.12 compiles without warnings but the Python runtime rejects most covered sentences (parse rate 11.5% instead of 56.7% on an early version; that comparison also includes one small grammar fix). The flag is not used.
- **GF's Haskell export needs a `pgf` package that is not on Hackage.** It is built from the GF source.
- **The first back-reference detector missed "that player" and similar.** It reported 28.7%. The corrected figure is 33.9%, and no number here uses the old one.
- **Added beyond the prompt:** the novelty breakdown, the hole count, and the Haskell language server with its wrapper `bin/hls` for the editor.

## Open decisions for the owner

1. Should the tree record wording choices that carry no meaning, such as clause order, or should the round-trip law hold only up to variants?
2. Should "this creature" and the card's own name stay distinct? They are merged now, which makes exact rendering of printed text impossible.
3. Should a pronoun bound inside its own sentence stay out of scope? Much of the set-aside third may be of this kind, which has not been counted.
4. What parse rate on unseen patterns counts as success? 35.8% is the baseline.
5. May later sessions reuse this held-out set? Each reported run leaks a little. One option is to split off a development set from training.
6. Should normalization and segmentation, now Python regular expressions, move into the grammar or into Haskell?

## Proposed next session

1. Split a development set from the training side, and measure parse correctness on a larger random sample by a reader who did not write the grammar.
2. Add three general constructions instead of single sentences: relative clauses, coordinated subjects, and "for each" as a modifier of any amount.
3. Count the set-aside sentences by where the antecedent is: same sentence, same ability, or elsewhere. That sizes the reference-resolution work.
