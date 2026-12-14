# Bidirectional Oracle grammar: architecture draft

Dec 10, 2026 · Davide

## Status and scope

This draft proposes one grammar that both renders cards to Oracle-style text and parses Oracle text to card source. It replaces per-card conversion by agents.

- **Status:** draft v0, not approved. An agent wrote it without access to the source code.
- **Evidence:** three reports at commit `ab37664d`: `analysis/architecture-facts.md`, `analysis/whiteboard-facts.md` and `docs/analysis/compiler-readiness/REPORT.md`. Where the code contradicts this draft, the code wins and the draft is corrected.
- **In scope:** the grammar, the renderer, the parser, reference resolution, holes, equivalence checking, overrides and evaluation.
- **Out of scope:** kernel changes (including offering actions through `forbid`), the card editor and network play.
- **Examples:** every example here illustrates a class of text. None is a target to make work. The syntax shown is illustrative, not normative.

## Research claims

The architecture tests five claims, and each has a measurement that can refute it. The owner sets the thresholds; proposals are under Phases.

| Claim | Refuted if |
| --- | --- |
| C1. The typed card language can serve as the abstract syntax of Oracle English, with one grammar used for both rendering and parsing | Rendering cannot reproduce most corpus sentences without whole-sentence linearizations |
| C2. Composition reaches text never seen whole | Clause-level rules translate less than half of held-out abilities whose clauses are all known |
| C3. Reference resolution reduces to a discourse context plus effect analysis on the typed program | Held-out abilities with back-references need rules tied to particular wording |
| C4. With typed holes, agents extend vocabulary and grammar and never write card code | The override count keeps growing with the corpus |
| C5. Equivalence modulo declared equations makes differential checking usable | The false-positive rate of differences stays near the measured 83% |

## Measured baseline

Mining whole sentences cannot work, and composition is the only route with evidence behind it. All values come from the readiness report at `ab37664d`; coverage rows count text as seen when it occurs in a card with no unfavourable or stale check.

| Measure | Value |
| --- | --- |
| Oracle lines present word for word in card comments | 99.88% |
| Skeleton clusters with one consistent form | 94.9% |
| Sentence skeletons seen only once, converted corpus | 83% |
| Unconverted cards (no known gap) with every sentence seen before | 16.1% |
| Same cards convertible by slot-filling productions | 4.5% |
| Same cards the template drafter writes whole | 1.9% |
| Same cards with every clause seen before, rough split | 34.3% |
| Clause skeletons covering half of unconverted clause uses | 201 |
| Unconverted cards exactly one sentence short | 58% |
| Unconverted abilities with an object back-reference | 29.0% |
| Back-references resolved by the card itself or a bound name | 27 of 40 read |
| Structural differences that are equivalent in meaning | at least 83% |
| Agent-written cards found wrong in blind checks | 4.4% |
| Gate-only cards estimated wrong | about 1% (0.2–5.4%) |

Card comments align abilities to code. They do not align sentences or clauses, so clause-level pairs cannot be mined from the corpus as it stands.

## Invariants

These rules are normative. An agent executing this architecture does not relax them.

1. **Generated card files are never edited.** A wrong card is fixed in the grammar, in the kernel or prelude, or by a tracked override.
2. **The card language is the abstract syntax.** The grammar targets `.card` source and never emits IR.
3. **Linearizations live with the vocabulary.** Each form declares how it is said beside its definition.
4. **Round-trip acceptance.** A parse is accepted only if rendering it reproduces the input sentence after normalization.
5. **Failure is explicit.** Text that cannot be translated becomes a typed hole. A hole poisons its ability, and a card with a hole is never counted as played.
6. **No silent choice.** Surviving parses that are not equivalent produce an ambiguity hole.
7. **Composition only.** A linearization covering a whole sentence is marked as an idiom, and idioms are counted.
8. **Every linearization is gated.** It type-checks in isolation, cites the Comprehensive Rules it relies on, and has a corpus witness.
9. **The grammar language is declarative and not Turing-complete.** What it cannot express goes in a Rust semantic function, counted like a kernel verb.
10. **Evaluation is blind.** A card under evaluation is excluded from everything mined or learned.
11. **Output is deterministic.** The same Oracle snapshot and grammar version give the same bytes.

## Components

The grammar is a property of the vocabulary: each form says how it is worded, the renderer applies that, and the parser inverts it. The existing compiler, capability gate and `tcg check` stay unchanged downstream.

Pipeline (a diagram in the original doc):

- Oracle text (pinned snapshot) → Parser (candidate trees) → Discourse pass (binds references) → Card source (holes where translation fails) → existing pipeline (compiler, gate, checks).
- The Vocabulary, with its linearizations, feeds both the Parser and the Renderer.
- Card source → Renderer (source to text) → Rendered text, which must match the Oracle text: every parse is rendered back.

### Abstract syntax

The abstract syntax is the existing card language with its types (`Int`, `Bool`, `Player`, `Players`, `Object`, `Objects`, `Target`, `Targets`, `Mana`, `Pred`, `Cost`). One extension is proposed: zone as part of an object's type. Today a verb applied to an object in the wrong zone compiles, and a parser would make that mistake silently.

### Linearizations

Each kernel form, prelude verb, selector and `Mod` declares its Oracle wording beside its definition.

```lisp
(defverb destroy ((x :objects)) :stmt
  :cr  (<rule numbers>)
  :say ("destroy" (np x)))
```

- A linearization is a record, not a string. It holds the text, its contributions to the program header, the bindings it introduces and requires, and agreement features.
- One linearization per form is canonical and used for rendering. Others are parse-only.
- The lexicon (numbers, card types, subtypes, counter kinds, keyword names) is generated from the Oracle snapshot, the Comprehensive Rules and the keyword registry.

### Renderer

The renderer turns card source into Oracle-style text. The first mention of a binding renders its full phrase, and later mentions render as a pronoun or a demonstrative phrase. It records which subform produced which span of text. That map is the clause-level alignment the corpus lacks.

### Parser

The parser normalizes text with the existing functions for self-reference and reminder text. A chart parser proposes candidate trees over the context-free backbone of the linearizations, and types prune the candidates. Each survivor must pass round-trip acceptance.

### Discourse pass

The discourse pass resolves references using a context of referents. Each referent has a type, a salience and a binding state (`Live`, `Moved`, `Result`), which the IR already tracks. The rules apply in this order:

1. The reference is the card itself.
2. The reference reuses a name already bound.
3. A value read after its object moves is saved before the statement that moves it.
4. An object referred to after a zone change is followed to its new zone.
5. A later sentence that modifies an earlier construct is attached to it.
6. A pronoun over a plural referent becomes a loop or a condition.

No rule may depend on wording beyond the class of the referring expression. A reference no rule resolves becomes an ambiguity hole.

### Holes

Every hole carries its expected type, the bindings in scope and the Oracle span it stands for.

| Kind | Cause | Fix |
| --- | --- | --- |
| Grammar | No accepted parse | Add or correct a linearization |
| Vocabulary | The parse uses a declared form that has no implementation | Implement the form in the kernel or prelude |
| Ambiguity | Several inequivalent parses, or an unresolved reference | Add a constraint or a discourse rule |

A vocabulary gap is a stub form: a signature and a linearization with no implementation, linked to its row in `cards/gaps.tsv`. The capability gate refuses any card that uses a stub.

### Equivalence engine

The equivalence engine decides whether two forms mean the same modulo declared equations: prelude definitions, commutativity and renaming of bindings. The first version is the existing normal form. The target is equality saturation over an e-graph, with the cheapest term of each class as the canonical form.

### Overrides

A hand-written card file takes precedence over generated output. Overrides are counted and pass the same checks as generated cards. When generated output becomes equivalent to an override, the override is flagged as redundant.

### Storage

Generated cards live outside `cards/oracle` until `scripts/corpus.py` distinguishes cards with holes. Each generated file records the Oracle snapshot and the grammar version that produced it.

## Role of agents

Agents maintain the language and the grammar, and never write card code into the corpus.

| Work | Trigger | Accepted when |
| --- | --- | --- |
| Implement vocabulary | Vocabulary hole | The stub's gap row closes and the affected cards compile and pass their checks |
| Add or fix a linearization | Grammar hole or render mismatch | It passes the linearization gate, and differential results improve across its whole group with no regression |
| Add a discourse rule | Ambiguity hole | Same, measured on held-out abilities |
| Write an override | Owner decision only | It is counted and re-checked for redundancy at every regeneration |
| Propose a hole fill | Any hole | Never merged as a card; used as evidence for one of the rows above |

A hole fill is generated under the hole's type and scope, so a small local model with constrained decoding can produce it.

## Verification and metrics

Every claim is tracked by a metric measured on cards the grammar was not built from.

| Metric | Tests | Baseline |
| --- | --- | --- |
| Render exact-match rate per sentence, by trust tier | C1 | Not measured |
| Whole cards converted, held-out | C2 | Drafter: 1.9% |
| Abilities converted, held-out | C2 | Drafter: 27% |
| Back-reference abilities resolved to an equivalent form | C3 | Not measured |
| Counts of idioms, semantic functions and overrides | C4 | 0 |
| False-positive rate of differential differences | C5 | At least 83% |
| Wrong cards per 100 blind-judged | Correctness | Agents: 4.4 |
| Holes by kind | Remaining work | Not measured |

Two cautions apply to the trust tiers:

- 1,415 of the 3,268 cards with a favourable check have only a scenario behind them, which tests chosen behaviour and not every sentence.
- 38% of gate-only cards were written by the drafter by copying. Results are reported with and without them.

## Phases

Phase 3 is the go/no-go point. If composition fails there, parser work stops and the renderer remains as a verification tool. The thresholds are proposals for the owner to set.

1. **Phase 0: prerequisites.** `scripts/corpus.py` stops counting cards with holes as played. Each raw file records its Oracle snapshot. The verification record gains a converter field. The blind harness excludes the sampled card from mining.

    *Exit:* the existing drafter is scored on 100 random converted cards, and the result repeats exactly.
2. **Phase 1: renderer.** Linearizations are written for the most-used forms.

    *Exit:* the render exact-match rate is measured over the whole corpus, the span-to-subform alignment is emitted, and each mismatch is classed as card error, missing linearization or wording variant.
3. **Phase 2: parser with holes.** It covers abilities that contain no references.

    *Exit:* it beats the drafter on held-out cards (1.9% whole, 27% of abilities) with at most 1 wrong in 100 blind-judged.
4. **Phase 3: composition test.** Clause-level linearizations cover triggers, costs, conditions and durations.

    *Exit:* they translate at least half of held-out abilities whose clauses are all known but whose whole skeleton is not.
5. **Phase 4: discourse pass.**

    *Exit:* it gives an equivalent form for 90% of 100 random abilities with a back-reference from cards with a favourable check, with each difference judged.
6. **Phase 5: equivalence and regeneration.** Regeneration runs in the commit gate, and overrides are checked for redundancy.

    *Exit:* the differential false-positive rate falls below a threshold the owner sets.
7. **Phase 6: research extensions.** Typed-hole filling by a constrained local model, library learning that proposes prelude candidates from the corpus, and the card editor on the same grammar.

## Open decisions

Nine decisions belong to the owner, and agents must not settle them.

- [ ] Whether zone, and possibly card type, becomes part of an object's type, and how far.
- [ ] Where linearizations are written: beside each definition in `cards/prelude.card`, or in a sibling file. Kernel forms need a place too.
- [ ] Whether vocabulary stubs replace `cards/gaps.tsv` or reference it.
- [ ] How a linearization receives the rest of the card when wording depends on context.
- [ ] Whether multi-face cards, Sagas and Classes render from surface forms or desugared forms.
- [ ] Whether equivalence extends `normal.rs` or uses an e-graph, and how binders are handled.
- [ ] How Oracle wording changes over time are represented: versioned variants or a snapshot-specific lexicon.
- [ ] The policy for idioms: a maximum count or a review rule.
- [ ] Whether a hole poisons one ability or the whole card when abilities are linked.

## Risks

The largest risk is that Oracle English is not a tree-shaped image of the program.

1. **Word order differs from program structure.** Targets appear mid-sentence but bind in the header, and a later sentence can modify an earlier statement. Record-valued linearizations must absorb this.
2. **Composition is unproven.** Clause coverage was measured with a rough split, and seeing a clause is not translating it.
3. **Reference evidence is thin.** It rests on 40 abilities of one class, read by one reader.
4. **Context dependence.** The same sentence can need different code depending on the rest of the card.
5. **Circular evidence.** Drafter-written cards agree with each other by construction and confirm nothing.
6. **Escape-hatch growth.** Semantic functions can swallow the grammar, so their count is a tracked metric.
7. **Binders in e-graphs.** Equality saturation over terms with bound names is a known hard problem.

## Prior art

The design combines seven existing lines of work. The combination over a typed, non-Turing-complete game language is the part that appears to be new; MTG Arena's parser internals are unpublished, so that comparison is limited.

| Work | What this draft takes from it |
| --- | --- |
| [MTG Arena's rules parser](https://magic.wizards.com/en/news/mtg-arena/on-whiteboards-naps-and-living-breakthrough) | Card code generated from rules text, and fixing the parser in general instead of one card. Staff describe [classical grammar productions and regeneration at every release](https://tildes.net/~comp/14xt/why_i_decided_not_to_do_emrakul_and_how_we_shipped_it_anyway) |
| Grammatical Framework (Ranta) | Abstract syntax plus linearization, with one grammar for parsing and generation |
| Discourse Representation Theory (Kamp) | References resolved against a context updated sentence by sentence |
| Hazel (Omar and others) | Typed holes, so every partial program stays meaningful |
| Equality saturation (`egg`, Willsey and others) | Equivalence modulo rewrite rules, and canonical form by extraction |
| Lexicon induction for semantic parsing (Zettlemoyer and Collins) | Learning phrase-meaning pairs from sentence-meaning pairs |
| Library learning (Stitch, babble) | Mining reusable abstractions from a corpus of programs |

The academic rows are cited from memory and have not been checked against the papers.

## Sources

- [On Whiteboards, Naps, and Living Breakthrough](https://magic.wizards.com/en/news/mtg-arena/on-whiteboards-naps-and-living-breakthrough), Wizards of the Coast
- [Discussion with Arena staff replies on the card parser](https://tildes.net/~comp/14xt/why_i_decided_not_to_do_emrakul_and_how_we_shipped_it_anyway), Tildes
- `analysis/architecture-facts.md`, `analysis/whiteboard-facts.md` and `docs/analysis/compiler-readiness/REPORT.md` in the project repository, at commit `ab37664d`
