# Reply: Fable's response on the card language's toolchain (2026-11-30)

The third of three documents:

1. the opinion `2026-11-30-card-language-toolchain.md`;
2. Fable's response to it (given to the owner in conversation, not in the repository);
3. this reply, which checks the response against the code and gives the order the owner adopted.

The order is carried into `docs/ROADMAP.md` ("Tools over the cards as code"). With the opinion, this
reply moves to `docs/archive/opinions/` once acted on.

## Fable's points that needed the code, checked

| Fable's point | In the code (2026-11-30) |
|---|---|
| Keyword options can appear in any order | True: `args()` (`compile/mod.rs`) keeps them in a `HashMap`. One ast-grep pattern can't find every use, so the formatter must put options in a canonical order. |
| Strict options aren't everywhere | True. 8 `args()` call sites (first miscounted here as 25, which was lines), 4 `Named::finish` checks and 1 `all_read`; many forms read their options in loops of their own. Counting calls couldn't say which forms ignore an unknown option. A probe that put one into real uses of every form found 203 of 424 forms accepting it, mostly by ignoring arguments past the ones they read. |
| `defverb` hygiene is done by hand | Half true. `prelude::expand` is syntactic and renames the names a template binds (`n%k`). But it knows a binder only from a hand-kept list of 24 heads (`BINDERS`); `performs`, `counters-put` and `dealt-damage` aren't on it. The prefixed `let` names in monstrosity and earthbend are a habit more than a need. |
| Prelude definitions are invisible to tools | True: `lang-ref.py earthbend` and `lang-ref.py monstrosity` answer "no doc line". |
| The IR's `Debug` text is deterministic | True: no `HashMap` or `HashSet` in `tcg-ir`. |
| A scenario runner is needed | It exists, and both documents missed it: 52 `.sx` files in `cards/scenarios/`, run in the gate (players, actions, asserts). The scenario step's cost is agents writing those files, so the gain is tooling for `.sx`, not a new runner. |

## Taken from Fable's response

- **Strict options first:** it is a correctness fix. A card with an ignored option compiles and says
  something else.
- **One Rust reader as the source of truth.** It keeps comments; the tree-sitter grammar is checked
  against it.
- **Pre-fill only for templates seen several times** with identical code across card types, and
  only where every number, mana symbol and name maps to one place. **Pre-filled lines stay in the
  blind check.** The opinion's "exact by construction" was wrong.
- **The formatter is checked by IR hashes and by a comment check.** The hashes can't see comments.
- **Grouping by per-ability IR hash** finds one sentence written two ways, not the formatter.
- **Oracle sentences as workspace symbols** in the language server, so "how is this said?" is
  answered through the LSP tool agents already use.
- **Measuring:** normalize by Oracle lines or abilities per card, and count compile cycles per card.
  A ±10% spread between batches hides small savings.
- **Review rules from now on, with no code:**
  - a prelude definition cites the rule it implements and says no more than it;
  - a new form takes the same determiners (target, each, up to N, …) the same way as existing forms.

## Changed from Fable's response

- **Declarations stay beside the Rust arms, not in `.card` (`defintrinsic`).** The `//:` lines already
  sit above each arm, are machine-read, and are required by the gate. Moving 434 declarations into
  `.card` and testing that each matches its arm would bring back the drift the test exists to catch.
  Instead:
  - the `//:` shape line becomes a formal signature, checked by the compiler against its own form;
  - prelude definitions get the same doc and signature lines;
  - both are exported into one generated table that every tool reads.

  That is Fable's single source of truth, without a second place. Signatures also replace `BINDERS`:
  a form declares which argument it binds.
- **Rendering cards back to English (2b.4) is deferred.** English templates for every form cost a
  lot to keep, and a report that is often wrong gets ignored. The blind check does this job.
- **Static meaning checks (2b.1–3) are smaller than proposed:**
  - zone changes (400.7) are already enforced at run time by generational object ids, so a lint for
    "moved, then used without `new-object`" is enough;
  - "if you do" and "this way" already go through `as` bindings;
  - inferring when each value is fixed is deferred.

## The order adopted

1. **Strict options and a lossless reader.**
   - `finish()` in every form that reads options, with "did you mean".
   - Run over every card: each card rejected is fixed or blocked on a gap row.
   - The reader attaches leading comments to the next form.
2. **Signatures.**
   - Formal `//:` shapes, checked by the compiler.
   - Doc and signature lines on prelude definitions.
   - One generated table for every form.
   - `BINDERS` derived from the signatures (complete hygiene).
3. **Tree-sitter grammar for `.card` and `.sx`.** An agreement test against the Rust reader in the
   gate; ast-grep registration; the code-search skill and the hook treat `.card` like Rust.
4. **Language server for `.card` and `.sx`.** Diagnostics, hover, definition, references and
   completion from the table; Oracle sentences as workspace symbols.
5. **Formatter**, with canonical option order, in one commit, checked by IR hashes and a comment check.
   Then `tcg expand`, and the prelude split into modules.
6. **Index and pre-fill**, with per-ability IR hashes, under the restriction above.
7. **The conversion batch as the measurement.**
   - About 200 cards: snow, power-up and earthbend, plus the 95 left from `gaps-2`.
   - With them, Wonder Man, Kang and Hulk's pieces.

The work is on the `toolchain` branch, merged into `master` when it is done.
