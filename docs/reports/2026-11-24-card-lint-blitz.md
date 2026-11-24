# Session report: 2026-11-24 (eighth), the card lint, blitz

From commit `963b2735`.

- **Card lint** (`scripts/card-lint.py`, a gate step): six rules, each a mistake found in a converted card.
  It flags the 11 old wrong files it was tried on; the current pool is clean. Seventeen cards that made a
  simultaneous loss, damage or creation one player at a time were wrapped in `together` (101.4).
- **Blind check per batch** is now part of the card-conversion skill.
- **Blitz (702.152)**: prelude keyword, 16 cards (and Blitz of the Thunder-Raptor, which only shares the name).
  Blocked: Henzie (`prose/spells-have-alternative-cost-keyword`, `prose/named-cost-kind-reduction`),
  Ziatora's Envoy (`prose/cast-during-resolution`). The proposed body worked from the hand only and
  didn't check who controls the creature; dash and evoke had the hand-only flaw and were fixed (evoke
  without a test).
- **Blind check of the batch**: 4 of 17 (24%): two identical, Wave of Rats equivalent, Jaxis ours by the ruling.
  It also reviewed the keyword, and one of its concerns was a defect: an "enters tapped" replacement
  applied before blitz's or dash's own was lost (616.1). They set up their delayed trigger as the permanent
  enters now, and a delayed trigger a spell's own ability sets up so follows it onto the battlefield.
  Tests `blitz`, `blitz_with_other_enters_replacements` (failing first).
- **Freerunning** wasn't built: 702.173a judges the damage source as it was when it dealt the damage, which
  the state doesn't record.
