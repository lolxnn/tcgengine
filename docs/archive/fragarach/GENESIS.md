# Genesis: fragarach

## About this prompt

Another agent wrote this prompt from a conversation with the project owner, without access to
any source code. Its assumptions about files and tools may be wrong. When what you find
contradicts it, follow what you find, record the difference in the report, and keep the intent.

## What this project is

A research repository that tests one claim: Oracle text is a controlled natural language with a
typed abstract syntax, and one reversible grammar can both parse rules text into that syntax and
render it back.

Two documents in `docs/` give the background: the architecture draft and the theoretical
proposal. Read both first. If they are missing, stop and say so.

One point in them is overridden here. They describe the engine's card language as the abstract
syntax. In this repository the abstract syntax is designed here, from Oracle text alone. Mapping
it onto the engine's card language is a later, separate bridge and is not part of this work.

Chosen stack:

- Grammatical Framework (GF) for the grammar. Do not write your own grammar engine or parser.
- Haskell for tree passes, on the abstract syntax GF exports as Haskell types.
- Python for corpus handling and measurement.

## The engine project: one probe, then never again

An existing engine project lives at `../tcgengine`. This repository is not built on it.

Step 0 below is the only step allowed to read it. In that step:

- Treat `../tcgengine` as read-only. Never write, build, format or commit there.
- Look only for scripts that help import, normalize or analyze Oracle text, and for the Scryfall
  bulk file they read (a gzip with all Oracle text, probably in a git-ignored cache directory).
- Do not read its card files, its prelude, its engine source or its design documents. Nothing
  of its language or architecture is to be carried over.
- Copy the useful scripts here, each with a note of its original path and the commit it came
  from. Copy the bulk file into a git-ignored inputs directory here.
- Write down what you took, and what you looked at and left.

After step 0, behave as if `../tcgengine` does not exist. If a later step seems to need it,
stop and write the question down for the owner.

## Scope of this session

Do steps 0 to 5, then stop and report.

### 0. Probe

As described above. Keep it short: locate, copy, record.

### 1. Repository and toolchain

- Initialize git here. Commit in small steps. Do not push.
- Detect the platform; assume nothing about it.
- Install GF, a Haskell toolchain and a Python environment with the GF runtime bindings. Record
  exact versions in a lock or manifest file.
- Choose and document a directory layout that separates: local inputs, copied scripts,
  generated files, hand-written grammar, Haskell passes, Python harness, results and docs.
- Write `CLAUDE.md` with the invariants below, so later sessions inherit them.
- Provide one command that regenerates every result from the pinned inputs.

### 2. Pinned inputs and split

- Adapt the copied importer to read the local bulk file with no network access.
- Write a manifest with the SHA-256 of the bulk file. Do not commit large data.
- Fix the held-out split now, before any grammar work: assign each card by a hash of its Oracle
  id with a recorded salt, and write the split to a file. It never changes afterwards.

### 3. Corpus preparation and census

- Produce one record per card: Oracle id, name, Oracle text.
- Normalize the text: replace self-reference, remove reminder text, and mark open-class items
  such as card names and numbers. Segment it into abilities, sentences and clauses.
- On the training side only, count clause-level patterns and report the coverage curve: how
  many patterns cover which share of clause uses.
- Generate the lexicon (card types, subtypes, keyword names, counter kinds) from the bulk data.
  Do not type it by hand.

### 4. Seed grammar

Write a GF abstract syntax and an English concrete syntax for the highest-frequency clause
classes, chosen by the census and not by you or by this prompt. This probes the method; it is
not a coverage push. Stop when the time budget is reached.

Design rules for the abstract syntax:

- Categories are typed by what a phrase denotes: objects, players, numbers, predicates, costs,
  statements, conditions, abilities.
- A function stands for a meaning, not a wording. Two wordings of one meaning are two
  linearizations of one function.
- It composes. No function covers a whole sentence unless it is marked as an idiom.
- It contains nothing that would make it Turing-complete.
- Sentences with back-references ("it", "that creature", "this way") are counted and set
  aside. Reference resolution is out of scope for now.

### 5. Measurement and pipeline proof

- On the training side, measure: the share of sentences with at least one parse, the number of
  parses per sentence, and the round-trip rate (parse, then linearize, gives back the
  normalized input).
- At the very end, run the same measurement once on the held-out side and report numbers only.
  Do not read held-out text or failures.
- Export the abstract syntax to Haskell, compile it, and run one trivial pass over parsed trees
  to prove the pipeline.

## Out of scope

- Reference resolution, holes as a data structure, equivalence checking, library learning and
  model-based filling.
- Any bridge to the engine's card language.
- Anything in `../tcgengine` after step 0.

## Invariants for `CLAUDE.md`

1. Generated files are never edited by hand. Fix the generator or its input.
2. Failure is explicit. Text that cannot be parsed is reported as unparsed, never guessed.
3. Evaluation is blind. Grammar work never reads held-out cards.
4. Output is deterministic for the same pinned inputs and grammar version.
5. No whole-sentence function unless marked as an idiom, and idioms are counted.
6. Work on classes of text, never on one card. Examples illustrate a class; they are not
   targets. Report distributions and sample randomly when citing instances.
7. Every claim in a report is tagged MEASURED or INFERRED.
8. The engine project is not consulted.

## Working rules

- Aim for a useful result, not a polished one. Excluding toolchain installation, this session
  should take well under two hours.
- Toolchain installation and the first Haskell build are expected to be slow. Run them with
  visible progress. Any other command that takes a minute or more is probably wrong: stop it
  and investigate. Use timeouts and avoid commands that wait for input.
- If a GF compile suddenly becomes slow, a linearization type has grown too large. Shrink the
  type instead of waiting.
- Decide reversible details yourself and record them. For a decision that is hard to reverse or
  belongs to the owner, stop and write the question down instead of guessing.
- No network access beyond toolchain and package installation.

## Deliverable

Write `docs/reports/genesis.md` containing:

- what step 0 took from the engine project and what it left;
- what was set up, with tool versions and the directory layout;
- the pinned inputs and the split definition;
- the census: the coverage curve and the share of sentences set aside for back-references;
- the seed grammar: its categories, the number of functions and idioms, and the measurements
  from step 5 for both sides of the split;
- constructions that were awkward or impossible to express, and why;
- where this prompt was wrong and how you adapted;
- open decisions for the owner, and a proposed next session.
