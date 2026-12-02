# Step 5: the baseline audit (2026-12-02)

Master plan step 5. 100 playable cards that no check had looked at, each converted again blind and given
scenarios written from the text; every difference judged by the rules. **Result: 1 card wrong in 100, a
baseline of 1% (Wilson 95% interval 0.2%–5.4%); phase 2's stop rule stops a 100-card batch at more than 3
wrong cards.** The wrong card (Spreading Flames) is fixed; the same mistake was then found in 5 more cards
by searching for its shape (not changed here, see "What each error class found").

Files: `cards/census/step5/` (the sample, the blind conversions, a README), the scenarios
`cards/scenarios/step5-baseline-1.sx`…`-4.sx`, the record rows (batch `step5-baseline`) in `cards/verify/`.

## Method

- **Sample.** Every card with a gate `pass` row and no `blind` or `scenario` row in the verification record
  at commit 4e35ac7c: 6,869 cards (of 9,341 with a gate pass; 2,472 had a blind or scenario row). 100 drawn
  with `random.Random(20261202).sample` over the sorted stems. Command (reproduces `sample.txt` exactly,
  checked): `python3 -I scripts/sample-unchecked.py 20261202 100 OUT --at 4e35ac7c`.
- **Blind conversion.** Each card written again from `cards/raw` and `cards/rulings` by agents that were not
  to see the existing card (`cards/census/step5/blind/`, 100 files, all `playable`). **Three breaches:** for
  `crystalline-nautilus`, `blossoming-calm` and `nasty-end`, an ast-grep search over `cards/oracle` showed
  the converter a line of the existing card. All three compare equal and none is the wrong card; leaving them
  out gives 1 in 97 ≈ 1.0%, interval 0.2%–5.6%: nothing changes.
- **Comparison** in normal form (step 3): `python3 -I scripts/census-blind.py --compare --list
  cards/census/step5/blind` → 100 pairs, 100 compile on both sides, equal as compiled 92, equal in normal
  form 94, differ 6.
- **Judging.** The 6 differing pairs went to a judge agent as A and B, anonymized (it did not know which was
  the existing card), with the Oracle text, rulings and `cargo cr`; unblinded afterwards; each verdict's rule
  read again by the coordinator.
- **Scenarios** written from the Oracle text, rulings and rules only (not from either conversion): 195 over
  the 100 cards, all pass against the existing cards. Then one more for the fix (below): 196, all pass
  (`./target/release/tcg xmage --file cards/scenarios/step5-baseline-N.sx`: 40, 37, 56, 63).

## Verdicts

| card | verdict | class | rule | what |
|---|---|---|---|---|
| Chalice of the Void | equivalent | – | – | `:by` absent vs `:by (players)`: `player_ok` with None matches every caster |
| Kami of Celebration | equivalent | – | – | the pattern option `:from exile` vs the predicate `(cast-from exile)`: the same cast zone |
| Rakdos, Patron of Chaos | equivalent (medium confidence) | – | 118.12, 608.2d | optional sacrifice cost vs a guarded `may`; open edge below |
| Demonic Counsel | **blind wrong**, existing right | choice | 701.23d | the blind delirium branch searched for up to one card; a search for "any card" must find one |
| Grist, Voracious Larva | **blind wrong**, existing right | sequence | 101.4, 608.2e | the blind −6 created the token copies one at a time (plain `for-each`); they enter at once (`together`; the Mirror-Style Master ruling) |
| Spreading Flames | **existing wrong**, blind right | choice | 115.6, 601.2d | `:any-number :min 1` refused zero targets; "any number of target creatures" allows zero (the Kuldotha Flamefiend ruling for the same wording) |

## The baseline

- Wrong existing cards: **1 in 100** (Spreading Flames). The blind errors (2) are errors of the check, not of
  the corpus, and don't count toward the rate; they are recorded (`second-wrong`).
- **Interval:** Wilson score, z = 1.96: center (p + z²/2n)/(1 + z²/n) = 0.0281, half-width
  z·√(p(1−p)/n + z²/4n²)/(1 + z²/n) = 0.0264 → **0.18%–5.45%**, rounded 0.2%–5.4%.
- **Stop rule** (phase 2): more than max(2 × 1% × 100, 3) = max(2, 3) = **3 wrong cards in a 100-card batch**
  (for a batch of size b: more than max(0.02·b, 3)).
- Cost (estimates, as recorded): blind ≈ 3–4.5k tokens per card (recorded `~3750`), scenarios ≈ 3.5k per
  card (`~1800` per scenario row, 196 rows), judge ≈ 17k per judged pair (6). About 0.83M in all, under
  the plan's 1.3–1.5M.

## The fix

Spreading Flames, `cards/oracle/spreading-flames--95bedd11-ed01-4cb1-bcdb-c5f9fdba8c79.card`:

```
before  (target ts creature-permanent :any-number :min 1 :divide 6)
after   (target ts creature-permanent :any-number :divide 6)
```

Now equal to the blind conversion in normal form. "Each chosen target gets at least 1" is 601.2d and is the
kernel's, not the card's (the division is announced with the targets, at least 1 each). New scenario
(`step5-baseline-4.sx`): "Spreading Flames: cast with no target, prowess triggers and nothing is dealt
damage", with Monastery Swiftspear; against the old card it comes out `ambiguous` (the runner had to guess a
target), against the fixed card `pass`.

## Caveats

- **Scenarios test only what someone thought to write.** All 195 passed against the existing cards,
  Spreading Flames included: nobody wrote a zero-target case. The error was found by the blind conversion
  alone. Scenarios guard what they state; they are not evidence of the cases they don't.
- **Shared mistakes.** Blind converter, existing converter and judge are the same model. A misreading all
  of them share leaves both conversions equal and is invisible here. The 94 equal pairs are agreement, not
  proof.
- **This sample is easier than phase 2's cards.** It is drawn from cards already playable, i.e. those the
  language could already say; phase 2 converts the cards that needed new pieces, and Commander-ranked
  cards with more text. The baseline is a floor for phase 2, not a forecast.
- **One error is a thin basis.** The interval spans 0.2%–5.4%; the stop rule's floor of 3 is what makes it
  usable.
- **The open Rakdos edge.** Rakdos, Patron of Chaos is "target opponent may sacrifice two nonland, nontoken
  permanents. If they don't, you draw two cards." The existing card pays an optional sacrifice cost; the
  blind one guards a `may` with a count. Judged equivalent with medium confidence. Untested and with no rule
  found: an opponent who controls only one such permanent, or permanents that can't be sacrificed (does the
  option exist; 608.2d says an impossible choice can't be made). Listed in `docs/ROADMAP.md`.

## What each error class found, and could a check refuse it

| class | instance | could a check refuse it? |
|---|---|---|
| choice: "any number" written with a minimum | Spreading Flames (`:any-number :min 1`) | **Yes, at compile or lint time.** `:any-number` with `:min` ≥ 1 contradicts itself in every case found: the Oracle text of each says "any number". The language has `:min` for "one or more" wordings, so the compiler can't refuse the pair blindly; `scripts/card-lint.py` can, reading the card's Oracle comment ("any number of target" with `:min N` ≥ 1). Shape search: `ast-grep --lang card -p '(target $T $S :any-number :min 1 $$$R)' cards/oracle` finds **5 more cards with the same mistake**: Fiery Justice, Fireball, Fury, Kuldotha Flamefiend (whose own ruling says zero targets may be chosen), Mythos of Vadrok. Not changed here (the brief allowed only this card); to fix as one class |
| choice: a search for "a card" written as up to one | Demonic Counsel, blind side | **Yes, at compile time.** `(search C P library any N)` with the predicate `any` is a search for a quantity only, which must find that many if it can (701.23d); `search-any` says it. The compiler can refuse `search` whose predicate is the trivial `any` and point to `search-any`. The corpus has no such use today (`ast-grep -p '(search $C $P library any $N)'`: 0), so the check costs nothing |
| sequence: simultaneous creation written one at a time | Grist, blind side | **Partly, at lint time.** A `for-each` whose body is only token creation (`create-tokens`, `create-token-copy`) is one action in the text ("for each …, create …"), which happens at once (101.4, 608.2e), so it should sit in `together`. A lint can flag a `for-each` with such a body outside `together`; it can't decide every case (a body with other steps may be sequential on purpose). Shape search (a `for-each` directly around the creation, not directly inside `together`): 2 + 1 cards — Mardu Siegebreaker ("for each opponent, create a tapped token that's a copy …"), Satya (up to one target, a single token: not affected), Adeline ("for each opponent, create a … token"). Candidates for review, not verdicts |

## Tooling lesson: blindness leaked three times

All three breaches came the same way: a converter searched for a form with ast-grep over `cards/oracle`,
which still held the card it was converting. `scripts/census-blind.py BATCH STEMS` already builds a copy
without the batch (for `lang-ref --cards`), but nothing stopped a search outside the copy. Proposals (for
the owner):

1. **A blind worktree.** `census-blind.py` creates a `git worktree` (under `target/`) with the sample's card
   files, scenarios that name them and their record rows deleted, and the blind agents work only there:
   every tool (LSP, ast-grep, lang-ref, drafts) then sees a corpus without them, with no per-tool rule.
2. **Or a wrapper.** The hook (`.claude/hooks/better-tools.py`) refuses, for an agent given a blind list,
   any search whose path is `cards/oracle` or `cards/scenarios` (only the copy is allowed). Weaker: the LSP
   index still holds the cards.
3. **`tcg verify sample SEED N [--at COMMIT]`**, the sampling of `scripts/sample-unchecked.py` in the CLI
   next to the record it reads, writing the sample as a record-backed list; and with (1), `--blind` to
   create the worktree from it.

Option 1 is the one that closes the leak for every tool.

## Recorded

`cards/verify/`, batch `step5-baseline`:

- `2026-12-02-blind-step5-baseline.tsv` (100 rows: 94 equal, 6 differs; Spreading Flames' row at its old
  hash) — `scripts/census-blind.py --compare --record --batch step5-baseline --tokens '~3750'
  cards/census/step5/blind` (the `--tokens` option added for this);
- `2026-12-02-blind-step5-baseline-judged.tsv` (9 rows: 3 equivalent, 2 second-wrong, 1 wrong, 3
  contamination notes) — `tcg verify record --check blind --from TSV`;
- `2026-12-02-blind-step5-baseline-judged-fix.tsv` (1 row: Spreading Flames equal after the fix);
- `2026-12-02-scenario-step5-baseline.tsv` (196 rows, all pass) — `tcg verify scenarios --files
  step5-baseline --batch step5-baseline --tokens '~1800'` (`--files`, `--batch`, `--tokens` added for this);
- `2026-12-02-gate-2.tsv` (1 row: Spreading Flames' new hash) — `tcg verify gate --write`.

**A record bug found on the way.** The reader took run files in order of their full name, and `-` sorts
before `.`: `2026-12-02-gate-2.tsv` was read before `2026-12-02-gate.tsv`, so the older gate row won and the
commit gate failed. It now orders files by name without `.tsv` (`DATE-CHECK` before `DATE-CHECK-2` and
`DATE-CHECK-LABEL`); no committed record had such a pair, so no earlier result changes.
