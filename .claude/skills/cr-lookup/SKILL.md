---
name: cr-lookup
description: CORE development skill. Look up, search and annotate Magic Comprehensive Rules with `tcg cr` (rule text, sub-rules, examples, citations, glossary, our status/reasoning notes, tests per rule). Use whenever implementing, designing, reviewing or citing a rule, instead of recalling rule numbers or grepping cr.txt.
---

# CR lookup: `tcg cr`

The Comprehensive Rules (`docs/cr/cr.txt`) are parsed on every run into rules, sub-rules,
examples, citations and the glossary. Our knowledge about rules lives in
`docs/cr/annotations.json` (checked in). Tests per rule are derived live from `/// CR:` comments
on test functions. Never cite a rule number from memory: look it up.

This is a core development tool: use it for every rule you design, implement, test, review or
cite, and keep the notes current in the same commit as the change they describe.

Run it as `cargo cr …` from anywhere in the workspace (alias in `.cargo/config.toml`; it builds
`tcg-cli` on first use). Below, `tcg cr` and `cargo cr` are the same command.

## Reading

```sh
tcg cr show 613.6              # rule + sub-rules + examples + note + tests, with chapter › section path
tcg cr show 616 --brief        # a whole section, one line per rule
tcg cr search loses all abilities          # every word must appear (case-insensitive); text + examples + notes
tcg cr search --regex "becomes? the target" --in 6 --limit 20
tcg cr search layer --status needed        # only rules with that note status
tcg cr search dies --glossary
tcg cr refs 614.5              # what it cites; which rules cite it or its sub-rules
tcg cr term "mana value"       # glossary entry
```

`--in PREFIX` filters by rule-number prefix: `6` (chapter), `61` (610–619), `613.` (one section).

## Annotating

One note per rule. Fields: `status`, `reasoning`, `code`, `design`, `tags`, plus `text_hash`
(written automatically).

| status | meaning |
|---|---|
| `needed` | in scope, not implemented yet |
| `partial` | implemented for a subset (say which in `reasoning`) |
| `implemented` | exact for everything the engine supports |
| `gated` | expressible, but the capability gate rejects cards that use it |
| `out-of-scope` | deliberately not planned (say why) |

```sh
tcg cr annotate 616.1 --status partial \
  --reasoning "Only fixed-amount damage prevention; commutes, so no 616.1 choice yet." \
  --code "crates/tcg-engine/src/state/apply.rs (replace)" \
  --design "docs/architectures/v0.4.md §5.3.1" --tag events
tcg cr annotate 616.1 --code new/path.rs --replace   # lists append unless --replace
tcg cr annotate 616.1 --clear
tcg cr status [--status needed] [--in 6] [--tests]   # --tests also lists tested rules without notes
```

Conventions:
- Write `reasoning` for the next session: why the status, the design decision, the pitfall.
  Link the design doc section in `design`, code in `code`.
- Tags group work: `layers`, `events`, `triggers`, `costs`, `lifetimes`, `loops`, …, and
  `stress:<card>` for stress-catalog cards that exercise the rule.
- Update notes in the same commit as the code or design change they describe.
- In test comments, `/// CR: 601.2a-i, 509.1b (comment)` works: ranges expand, parenthetical
  comments are dropped.

## When the CR is updated

Replace `docs/cr/cr.txt`, then:

```sh
tcg cr check          # notes on removed/renumbered rules, notes whose rule text changed, test citations not in the CR
tcg cr rehash 613.6   # after reviewing a changed rule, accept its new text
```

`check` exits non-zero on problems; fix each before relying on the notes.

## Pitfalls

- Sub-rules skip the letters l and o; two-letter sub-rules exist (704.5aa).
- Shortcuts and loops are 733 (732 is day/night); illegal actions are 734.
- The text has quirks the parser handles: `119.1d.` (stray period), `606.5` (missing period),
  indented continuation lines, ranges with an en dash or a hyphen.
