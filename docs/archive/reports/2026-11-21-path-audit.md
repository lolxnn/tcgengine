# Duplicated-path audit (2026-11-21)

A review of the opinion `docs/archive/opinions/engine-and-calibration.md` (an outside read, without the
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
| S2 | Manifest / cloak (and `:transformed`) judged enters replacements against the face-up card | **Fixed**: the face change is applied before the move is proposed (as the modal double-faced land path did), and the hypothetical projection treats a face-down object as the 2/2 creature it will be; replacement patterns are matched against those hypothetical characteristics. Test: `enters_replacements_see_the_face_that_enters` |
| S3 | Tap and untap verbs ignored the current state ("becomes tapped" twice) | **Fixed** (701.26). Test: `tapping_a_tapped_permanent_does_nothing` |
| S4 | Basic land types' mana abilities ignored "can't activate" | **Fixed** (305.6, 602.5). Test: `intrinsic_mana_ability_obeys_cant_activate` |
| S5 | A copy of a kicked spell wasn't kicked (kicked lives in the log, keyed to the original) | **Fixed** (707.10): `kicked` follows a copy back to what it copied. Test: `copy_of_a_kicked_spell_is_kicked` |
| S6 | Damage from a source that left used current characteristics, not last known information (lifelink, infect, deathtouch) | **Fixed** (608.2h): `chars_or_lki`. Test: `damage_from_a_source_that_left_uses_lki` |
| S7 | "Your opponents can't win the game" was computed and never read | **Fixed** (104.2b). Test: `cant_win_is_obeyed` |
| S8 | Life could be "paid" while the life total can't change (the loss was then dropped) | **Fixed** (119.8), Phyrexian symbols too. Test: `life_cost_unpayable_when_life_cant_change` |
| S9 | A land played during resolution ignored extra land plays; free casts only as the front face | **Fixed** for land plays (305.2: one allowance, `land_play_left`, shared). Test: `land_played_during_resolution_counts_extra_plays`. Casting another face for free stays a capability gap |
| — | A "tokens created" trigger fired once per token for one creation | Fixed by S1 (the per-token split is gone) |

Also found by firing coverage the same day, the same family (a second way to read an object):
predicates (`owned-by`, `token`, `tapped`) read the live object of one that had just left, so
"whenever a nontoken creature you own dies" never triggered; fixed through last known
information (test `nim_deathmantle_dies_trigger_fires`).

Checked and found consistent: discard, sacrifice, destroy, draw, combat vs noncombat damage
results, leaving the battlefield, becoming the target, mana added, cast (commander tax, can't
cast), counters, control changes, turning face up, timestamps.

The method is worth repeating whenever a second producer of a rules event appears: the
production sites of each event are listed by `scripts/event-producers.py`, but the
comparison of properties needs reading.
