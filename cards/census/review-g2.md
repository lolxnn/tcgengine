# Census slice g2: changeling, devotion, different names, onto the battlefield attacking (2026-11-21)

A targeted slice after building four gaps: a seeded random 45 of the 235 untried corpus cards
matching them. **29 of 45 accepted (64%)**. The blocked cards fall mostly on ninjutsu (7 cards:
the next gap to build), then on choosing objects with different names (3), attacking a specified
player, enters transformed, kindred and bolster; three new gaps. 268k tokens for the conversion,
94k for the sampled second run.

## Review

- **Every file checked**; every doubt read or tested (a `choose :count N` from a smaller set
  takes it all: Disciple of Phenax reveals the whole hand).
- **Blind second run on a sample:** 15 cards, isolated. 8 identical; of the 7 differences, 5
  are equivalent readings (dies vs a move to the graveyard, `may` vs `:up-to 1`, a let name, an
  else-branch vs `together`, the attacker named two ways), and 2 led to changes:
  - **A kernel defect (Aspect of Hydra):** a continuous effect from a resolving spell or
    ability re-read its numbers on every layer pass, so "+X/+X where X is your devotion" followed
    later devotion. 611.2c fixes them on resolution: the kernel now evaluates an effect's
    power/toughness numbers as it's created (a granted CDA, or a number reading the affected
    object, stays live). It affected 8 pooled cards, fixed for all at once; a test
    (`effect_values_fixed_on_resolution`).
  - **Chief Montgomery Scott:** one "next time" effect holding two replacements might end after
    the first; the second run's two effects, one per kind, adopted.

## Gaps

New: attacker-becomes-unblocked-trigger (40), player-becomes-target (8),
triggered-ability-functions-from-exile (5).
