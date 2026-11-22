---
name: cr-lookup
description: CORE development skill. Look up, search and annotate the Magic Comprehensive Rules with `cargo cr` (rule text, sub-rules, examples, citations, glossary, our status/reasoning notes, tests per rule). Use whenever designing, implementing, testing, reviewing or citing a rule, instead of recalling rule numbers or grepping cr.txt.
---

# CR lookup: `cargo cr`

`crates/tcg-cr` parses `docs/cr/cr.txt` (CR effective Nov 6, 2026) on every run. Our knowledge
about rules lives in `docs/cr/annotations.json`. Tests per rule come from `/// CR:` comments.
**Never cite a rule number from memory: look it up.** Rule numbers recalled from memory have
been wrong before (shortcuts are 733, not 732; regeneration is 701.19, not 701.15).

**An apparent open choice is almost always answered by the CR.** When a rules behaviour looks
like a design decision or an inconsistency (face-down objects, special actions, ordering,
visibility, timing), search the CR before asking anyone; bring a decision to the user only when
the CR genuinely leaves it open.

`cargo cr …` works from anywhere in the workspace (alias in `.cargo/config.toml`; builds
`tcg-cr` in release on first use, then ~0.1 s per query).

## Reading

```sh
cargo cr show 613.6              # entry + sub-rules + examples + note + tests, with chapter › section
cargo cr show 616 --brief        # a whole section, one line per entry
cargo cr search loses all abilities      # every word must appear (case-insensitive): text, examples, notes
cargo cr search --regex "becomes? the target" --in 6 --limit 20
cargo cr search layer --status needed    # only entries whose note has that status
cargo cr search dies --glossary
cargo cr refs 614.5              # what it cites; what cites it or its sub-rules
cargo cr term "mana value"       # glossary entry
```

`--in PREFIX` filters by number prefix: `6` (chapter), `61` (610–619), `613.` (one section).
Search matches words literally ("lose" doesn't find "loses"); use `--regex` for variants.

## Annotating

One note per entry: `status`, `reasoning`, `code`, `design`, `tags`, and `text_hash` (written
automatically: FNV-1a 64 of the entry text, so a changed rule shows as STALE).

| status | meaning |
|---|---|
| `needed` | in scope, not implemented yet |
| `partial` | implemented for a subset (say which in `reasoning`) |
| `implemented` | exact for everything the engine supports |
| `gated` | expressible, but the capability gate rejects cards that use it |
| `out-of-scope` | deliberately not planned (say why) |

```sh
cargo cr annotate 616.1 --status implemented \
  --reasoning "…why, design decision, pitfall…" \
  --code crates/<crate>/src/<file>.rs --design "docs/architectures/v0.5.md §5.3.2" --tag events
cargo cr annotate 616.1 --code new/path.rs --replace   # lists append unless --replace
cargo cr annotate 616.1 --clear
cargo cr status [--status needed] [--in 6] [--tests]   # --tests: tested entries without notes too
```

Conventions:
- Write `reasoning` for the next session: why the status, the design decision, the pitfall, the
  ruling that settles it (card and date).
- Update notes in the same commit as the code or design change they describe.
- Tags group work: `layers`, `events`, `triggers`, `costs`, `lifetimes`, `loops`, `identity`, …
- Test comments: `/// CR: 601.2a-i, 509.1b (comment)` on or up to four lines above the `fn`;
  ranges expand, parenthetical comments are dropped.

## When the CR is updated

Replace `docs/cr/cr.txt`, then:

```sh
cargo cr check          # notes on removed/renumbered or changed entries; test citations not in the CR
cargo cr rehash 613.6   # after reviewing a changed entry, accept its new text
```

`check` exits non-zero on problems and runs in CI.

## Pitfalls

- Sub-rules skip the letters l and o; two-letter sub-rules exist (704.5aa).
- The text has quirks the parser handles: `119.1d.` (stray period), `606.5` (missing period),
  indented continuation lines, ranges with an en dash or a hyphen.
- zsh: in loops over rule numbers write `"${r}"`, not `"$r[ .]"` (array subscript).
