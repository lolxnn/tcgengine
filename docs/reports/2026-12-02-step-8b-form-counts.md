# Step 8b: the paper's form counts were IR variant counts (2026-12-02)

The paper "What formalizing Magic's card text taught us" (claude.ai artifact `Wx8vS9yt71PiSukfPFoPB5`)
gives per-family counts of the card language's forms: Verb 62, Pred 62, Mod 86, EventKind 33. Those are
the numbers of **variants of the IR enums** in `crates/tcg-ir/src`, not the numbers of forms a card can
write. The two differ: one form can compile to several variants or to none of its own (a prelude
definition expands to other forms), and some variants have no form of their own.

## The IR variant counts (what the paper counted)

```sh
for E in Verb Pred Mod EventKind; do
  ast-grep scan --inline-rules "id: v
language: rust
rule:
  kind: enum_variant
  inside:
    kind: enum_item
    stopBy: end
    has:
      field: name
      regex: ^$E\$" crates/tcg-ir/src --json=stream | wc -l
done
```

| Enum | Variants |
|---|---|
| `Verb` | 62 |
| `Pred` | 62 |
| `Mod` | 86 |
| `EventKind` | 33 |

## The documented forms (the real breakdown)

Count of `### ` entries under each `## ` family of `docs/language-reference.md`, regenerated first
(`python3 -I scripts/lang-ref.py`; no change) and counted with a scratch script that walks the file's
headings (`##` sets the family, `###` adds one). It agrees with the table the generator writes at the top
of the file, which also reports 0 forms without a doc line in every family.

| Family | Forms |
|---|---|
| Card fields | 26 |
| Abilities | 6 |
| Rules of a static ability or an effect | 12 |
| Statements: targets, choices, control flow | 24 |
| Verbs: statements that change the game | 62 |
| Cost parts | 16 |
| Expressions | 87 |
| Predicates | 71 |
| Modifications: what an `affect` or an effect changes | 80 |
| Event patterns: what triggers and replacements match | 39 |
| **Compiled forms** | **423** |
| Prelude verbs (`cards/prelude.card`) | 41 |
| Prelude selectors | 4 |
| Keywords defined in the prelude | 94 |
| **Prelude definitions** | **139** |
| **Total** | **562** |

The plan's figure (423 compiled + 137 prelude = 560) is the count at commit a609cb02 (2026-12-01). The
recount on 2026-12-02 gives two more prelude definitions, 139: `manifest-dread-as` (cc164f03, step 1b)
and `search-any-of` (6e86fd11, step 5's follow-up). Found by running the same script on
`git show COMMIT:docs/language-reference.md` (a609cb02: 423 + 137; cc164f03: 423 + 138) and
`git log -p -- docs/language-reference.md` for the added `### ` lines. The compiled count is unchanged.

Read against the paper: verbs 62 forms against 62 `Verb` variants (equal in number; the two lists were
not compared name by name), predicates 71 forms against 62 variants, modifications 80 against 86, event
patterns 39 against 33. The paper's other families (expressions, statements, cost parts, card fields,
abilities, rules) have no variant count to compare, and its prelude counts are not variant counts at all.
