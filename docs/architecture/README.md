# The architecture of tcgengine

The one design document of the project. The code is the source of truth; these files are its compression: what exists,
how it works, why it is so, and the rules it follows. What is being worked on is in `docs/MASTER_PLAN.md`; what is open,
in `docs/ROADMAP.md`. Everything else under `docs/` that isn't generated is a record in `docs/archive/`, not read.

Status: **every area written 2026-12-14 (slice 1 reviewed; slice 2 first draft)**. Not yet authoritative; the documents it replaces are
still in place until the folder is complete and the owner approves it.

## The rules of this folder

1. **Written from the code.** Every claim can be checked against the code it names. Where a document and the code
   disagree, the code wins and the document is corrected.
2. **Stable ids, never renumbered.** Every section has an id in its heading, `{#area.topic.subtopic}`, lowercase words
   joined by dots and hyphens. An id is never changed, reused or deleted. Code cites a section by its id:
   `// arch: engine.events.batch`. A section that no longer holds is marked **Superseded** with the id that replaces it,
   and kept.
3. **Additions, not rewrites.** A design change adds a section or marks one superseded; it is approved by the owner and
   recorded in the section with its date. Corrections to match the code need no approval.
4. **Every section states its status**, on the line after its heading:
   - **Built**: with the files that do it (`crates/tcg-kernel/src/events/propose.rs`).
   - **Designed**: decided, not built, with the decision's date.
   - **Deferred**: decided not to build now, with why.
5. **Why, not only what.** A design choice comes with its reason and, where the rules decide it, the rule number from
   `cargo cr`. Policies that no code shows (what is quarantined, the escape rule, the card language's conventions) are
   written here.
6. **Nothing generated is copied.** The form-by-form language reference (`docs/language-reference.md`), the file list
   (`docs/code-map.md`), the coverage numbers and the rules text (`cargo cr`) are linked, never restated. A section says
   what a family of forms is for and how it is compiled and run; the reference says each form.
7. **Compression.** A section says what a reader needs to change the code safely: the concepts, the invariants, the
   data flow, the reasons, the traps. Not every function. Short sentences; tables where they help; no history (that is
   in the reports and git).
8. **n players.** Nothing is described for two players only.

## The areas

| File | Id prefix | What it covers | Status |
|---|---|---|---|
| `principles.md` | `principles` | The standing rules: never approximate, composition over vocabulary, fix classes, n players, determinism, calibration | first draft |
| `engine/` | `engine` | The kernel: state and events, frames and the turn, casting and mana, characteristics and layers, triggers and replacements, the interpreter, the card database, the game API, invariants | reviewed |
| `language/` | `language` | The card language: the reader, the compiler and its checks, the IR, the prelude, the normal form and hashes, signatures, the language server and formatter | reviewed |
| `cards/` | `cards` | The corpus and its scope, card files, gaps, quarantine, the verification record | first draft |
| `authoring/` | `authoring` | The pipeline from Oracle text to a committed card: fragarach drafts, tiers, review, blind checks, scenarios, batches, gaps closed after each | first draft (partly Designed) |
| `fragarach/` | `fragarach` | The Oracle-text compiler: grammar, references, core language, typed IR, saying back, the engine backend | first draft (Designed) |
| `verification/` | `verification` | Tests, scenarios, the gate, runtime invariants, the XMage ratchet, the agreement ratchet, golden hashes, the bench | first draft |
| `tools/` | `tools` | `tcg` and its subcommands, `tcg query`, `cargo cr`, scripts, the toolchain and a new machine | first draft |
| `web/` | `web` | The simulator, online play | first draft |
| `variants/` | `variants` | Commander and other variants, granted abilities, the stress catalog | first draft |
