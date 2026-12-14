# A reversible grammar for Oracle text: theoretical proposal

Dec 10, 2026 · Davide

Oracle text is a controlled natural language, and a typed card language can serve as its abstract syntax. One declarative grammar would then parse rules text into typed programs and render programs back into rules text.

## Formal model

The system is five layers, and each is a known formal object.

1. **Abstract syntax.** Every card-language form is a typed function symbol, and a card is a well-typed term. The language is deliberately not Turing-complete.
2. **Concrete syntax.** Each function symbol has a linearization into a record of strings and features. Together they form a parallel multiple context-free grammar, which is more expressive than a context-free grammar and still parses in polynomial time. Parsing and rendering are one relation read in two directions.
3. **Discourse.** A sentence denotes a function from context to context. It reads the referents available and adds its own, and pronouns resolve against that context.
4. **Partiality.** A term may contain typed holes. A hole has an expected type and a typing context, so a partial card remains a checkable object.
5. **Equivalence.** Terms are compared modulo an equational theory of definitions, commutativity and renaming. The cheapest member of each class is its canonical form.

Two round-trip laws tie the layers together. Rendering a term and parsing the result returns that term up to equivalence. Parsing a sentence and rendering the result returns that sentence up to normalization.

## Techniques

Each layer has a published technique behind it; none needs to be invented.

| Layer | Technique | Source | Role in this system |
| --- | --- | --- | --- |
| Language | Controlled natural language | [Kuhn, Computational Linguistics 2014](https://aclanthology.org/J14-1005/) | Places Oracle text between English and formal notation, where full grammars are feasible |
| Grammar | Abstract syntax with reversible concrete syntax | [Ranta, Grammatical Framework, JFP 2004](https://www.cambridge.org/core/services/aop-cambridge-core/content/view/09C4B3F43447ADDB0F632C64F195BC9C/S0956796803004738a.pdf/grammatical_framework.pdf); [Ranta and others, 2020](https://research.chalmers.se/publication/517996/file/517996_Fulltext.pdf) | One declarative grammar gives both the parser and the renderer |
| Grammar | Parallel multiple context-free grammars | [GF book slides](https://www.grammaticalframework.org/gf-book/gf-book-slides.pdf) | Lets one phrase contribute to several places, such as a target named mid-sentence and bound in the header |
| Grammar | Invertible syntax descriptions | [Rendel and Ostermann, Haskell Symposium 2010](https://www.informatik.uni-marburg.de/%7Erendel/unparse/rendel10invertible.pdf) | Partial isomorphisms as the algebra of a description that runs both ways |
| Discourse | Discourse Representation Theory | [Stanford Encyclopedia of Philosophy](https://plato.stanford.edu/archives/sum2023/entries/discourse-representation-theory/) | A representation of the discourse that each sentence extends, used to resolve pronouns |
| Discourse | Context-dependent semantic parsing | [Zettlemoyer and Collins, ACL 2009](https://people.csail.mit.edu/mcollins/papers/acl09.pdf) | Explicit representations of salient entities carried between sentences |
| Learning | Lexicon induction | [Zettlemoyer and Collins, UAI 2005](https://people.csail.mit.edu/lsz/papers/zc-uai05.pdf); [Kwiatkowski and others, EMNLP 2010](https://homes.cs.washington.edu/~lsz/papers/kzgs-emnlp2010.pdf) | Grammar entries learned from sentences paired with meanings, without annotated derivations |
| Learning | Library learning | [Bowers and others, Stitch, POPL 2023](https://arxiv.org/abs/2211.16605v2) | Reusable abstractions extracted from a corpus of programs, as candidates for the prelude |
| Holes | Typed holes | [Blinn and others, OOPSLA 2024](https://arxiv.org/pdf/2409.00921) | A hole's type and typing context are handed to a language model as its prompt context |
| Holes | Type-constrained decoding | [Mündler and others, PLDI 2025](https://arxiv.org/abs/2504.09246) | Model output is kept well-typed during generation |
| Equivalence | Equality saturation | [Willsey and others, egg, POPL 2021](https://arxiv.org/abs/2004.03082v3) | Equivalence of terms modulo rewrite rules, in a Rust library |
| Equivalence | Slotted e-graphs | [Schneider and others, PLDI 2025](https://pldi25.sigplan.org/details/pldi-2025-papers/77/Slotted-E-Graphs-First-Class-Support-for-Bound-Variables-in-E-Graphs) | Terms that differ only in variable names are represented once |
| Limits | Undecidability of Magic | [Churchill, Biderman and Herrick, FUN 2021](https://drops.dagstuhl.de/entities/document/10.4230/LIPIcs.FUN.2021.9) | The game as a whole is undecidable, so analysis must rest on a restricted card language |

The closest industrial system is [MTG Arena's rules parser](https://magic.wizards.com/en/news/mtg-arena/on-whiteboards-naps-and-living-breakthrough), which turns rules text into engine rules in one direction. Its internals are unpublished.

## Contributions

The contribution would be the combination, applied to a large rules corpus that people wrote without a parser in mind. Novelty is judged against the sources above only; no wider literature review has been done.

1. **A reversible grammar for a real game's rules text.** The abstract syntax is a typed, restricted programming language, and the concrete syntax is the published Oracle wording.
2. **Reference resolution driven by program effects.** Whether a statement moves an object decides how a later pronoun is bound, so anaphora rules come from the language's own semantics.
3. **A taxonomy of typed holes.** Grammar gaps, vocabulary gaps and ambiguities are distinct holes, and each maps to one kind of repair.
4. **Language models confined to holes and grammar.** Models fill typed holes under type constraints or propose grammar entries, and never emit whole programs.
5. **Equivalence-aware differential evaluation.** Compiler output is compared with an independently written corpus modulo an equational theory.
6. **Corpus-driven language design.** Library learning proposes new abstractions, and lexicon induction proposes their wording.

## Open questions

Seven questions decide whether the theory holds for Oracle text.

- **Expressiveness.** Does Oracle English fit a parallel multiple context-free grammar with small records, or do some constructions need more?
- **Ambiguity.** Is the grammar unambiguous modulo equivalence, and can inequivalent parses be detected statically?
- **Round-trip laws.** Which law holds exactly and which only up to normalization?
- **Equational theory.** Does saturation terminate on terms with bound names, and is extraction of a canonical form stable?
- **Context dependence.** Can wording that depends on the rest of the card be captured by dependent types in the abstract syntax?
- **Learnability.** Can linearizations be induced from pairs aligned per ability, without clause-level alignment?
- **Decidability boundary.** Which analyses stay decidable per card when the game as a whole is undecidable?

## Sources

The role of each paper is taken from its abstract or opening pages, not from a full reading.

- [A Survey and Classification of Controlled Natural Languages](https://aclanthology.org/J14-1005/), Kuhn
- [Grammatical Framework: A Type-Theoretical Grammar Formalism](https://www.cambridge.org/core/services/aop-cambridge-core/content/view/09C4B3F43447ADDB0F632C64F195BC9C/S0956796803004738a.pdf/grammatical_framework.pdf), Ranta
- [Abstract Syntax as Interlingua](https://research.chalmers.se/publication/517996/file/517996_Fulltext.pdf), Ranta and others
- [Grammatical Framework book slides](https://www.grammaticalframework.org/gf-book/gf-book-slides.pdf), Ranta
- [Invertible Syntax Descriptions](https://www.informatik.uni-marburg.de/%7Erendel/unparse/rendel10invertible.pdf), Rendel and Ostermann
- [Discourse Representation Theory](https://plato.stanford.edu/archives/sum2023/entries/discourse-representation-theory/), Stanford Encyclopedia of Philosophy
- [Learning Context-Dependent Mappings from Sentences to Logical Form](https://people.csail.mit.edu/mcollins/papers/acl09.pdf), Zettlemoyer and Collins
- [Learning to Map Sentences to Logical Form](https://people.csail.mit.edu/lsz/papers/zc-uai05.pdf), Zettlemoyer and Collins
- [Inducing Probabilistic CCG Grammars from Logical Form with Higher-Order Unification](https://homes.cs.washington.edu/~lsz/papers/kzgs-emnlp2010.pdf), Kwiatkowski and others
- [Top-Down Synthesis for Library Learning](https://arxiv.org/abs/2211.16605v2), Bowers and others
- [Statically Contextualizing Large Language Models with Typed Holes](https://arxiv.org/pdf/2409.00921), Blinn and others
- [Type-Constrained Code Generation with Language Models](https://arxiv.org/abs/2504.09246), Mündler and others
- [egg: Fast and Extensible Equality Saturation](https://arxiv.org/abs/2004.03082v3), Willsey and others
- [Slotted E-Graphs](https://pldi25.sigplan.org/details/pldi-2025-papers/77/Slotted-E-Graphs-First-Class-Support-for-Bound-Variables-in-E-Graphs), Schneider and others
- [Magic: The Gathering Is Turing Complete](https://drops.dagstuhl.de/entities/document/10.4230/LIPIcs.FUN.2021.9), Churchill, Biderman and Herrick
- [On Whiteboards, Naps, and Living Breakthrough](https://magic.wizards.com/en/news/mtg-arena/on-whiteboards-naps-and-living-breakthrough), Wizards of the Coast
