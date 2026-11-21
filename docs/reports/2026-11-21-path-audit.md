# Duplicated-path audit (2026-11-21)

A review of the opinion `docs/opinions/engine-and-calibration.md` (an outside read, without the
code) noticed that several of the session's defects had one shape: **a rules event produced by
two code paths, where the second lost a property of the first** (token creation vs entering;
the free cast vs the full cast; chosen-color vs fixed-color mana; a replacement's substitute
move vs the move it replaced). Unlike "ordinary mechanics meeting", this can be checked a priori:
for each rules-visible event, list the paths that produce it and compare what each carries.

An agent read the kernel (read only) and reported nine suspects. Each was turned into a test
before any fix; the ones tested all failed, i.e. were real.

| | Suspect | Status |
|---|---|---|
| S1 | Created tokens skipped every "enters" replacement (enters tapped, with counters, as a copy) and token planeswalkers got no loyalty | **Fixed structurally**: tokens are created in a staging state (`Zone::Staging`, no zone of the rules) and enter by an ordinary move proposed right after (`frames/events.rs`, `after_batch`), so entering has one path. The special token handling for enters triggers is gone. Tests: `audit_paths::token_gets_enters_replacements`, `tokens_enter_like_everything_else` |
| S2 | Manifest / cloak (and `:transformed`) judge enters replacements against the face-up card | Open (a test to write; the MDFC land path already orders it right) |
| S3 | Tap and untap verbs ignored the current state ("becomes tapped" twice) | **Fixed** (701.26). Test: `tapping_a_tapped_permanent_does_nothing` |
| S4 | Basic land types' mana abilities ignored "can't activate" | **Fixed** (305.6, 602.5). Test: `intrinsic_mana_ability_obeys_cant_activate` |
| S5 | A copy of a kicked spell isn't kicked (kicked lives in the log, keyed to the original) | Open |
| S6 | Damage from a source that left uses current characteristics, not last known information (lifelink, infect, deathtouch) | Open |
| S7 | "Your opponents can't win the game" was computed and never read | **Fixed** (104.2b). Test: `cant_win_is_obeyed` |
| S8 | Life could be "paid" while the life total can't change (the loss was then dropped) | **Fixed** (119.8), Phyrexian symbols too. Test: `life_cost_unpayable_when_life_cant_change` |
| S9 | A land played during resolution ignores extra land plays; free casts only as the front face | Open |
| — | A "tokens created" trigger fired once per token for one creation | Fixed by S1 (the per-token split is gone) |

Checked and found consistent: discard, sacrifice, destroy, draw, combat vs noncombat damage
results, leaving the battlefield, becoming the target, mana added, cast (commander tax, can't
cast), counters, control changes, turning face up, timestamps.

The method is worth repeating whenever a second producer of a rules event appears: the
production sites of each event are listed by `scripts/event-producers.py`, but the
comparison of properties needs reading.
