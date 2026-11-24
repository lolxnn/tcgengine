# Session report: 2026-11-24 (fourth), rules read without their bindings

From commit `3dbd78ae`. Every `matches(ctx, &[], …)` and `eval(ctx, &[], …)` in the kernel was read.

- **611.2d, 101.2, 601.3b**: "can't cast", "as though it had flash", "play from the top", "can't be
  countered by", "can't sacrifice for costs", "must attack", "must block" and goad were judged
  without the bindings of the effect that made them. Reflector Mage's restriction did nothing.
  Harness test for "can't cast" and flash (`rules_on_players_with_bindings`, failing first); the
  others are the same change, without a test of their own.
- **608.2h**: last known information was cleared at each turn's start, also for what a lasting effect or
  a delayed trigger refers to: Reflector Mage's name was lost before the opponent's turn. Kept now for
  objects that effects and delayed triggers refer to.

Left, in `docs/ROADMAP.md`: a mana's `:only` restriction has no bindings.
