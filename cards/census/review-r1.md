# Census slice r1: a random sample of the uncovered corpus (2026-11-20)

The first slice outside the Commander set: 60 cards drawn at random (seed 20261121) from the
26,462 cards the coverage map counts as not attempted (not in the pool, not quarantined, no known
gap, never tried). The question: how much of the untried corpus converts today.

## Result

**51 of 60 accepted (85%)**, against 57% for the Commander set. The agents wrote 53; two were
blocked in review. 344k tokens for the first conversion (about 6,700 per accepted card, half the
Commander slices' cost) and 78k for the sampled second run.

So most of the untried corpus already needs nothing new; the blocked 15% fall on gaps, most of
them registered already.

## Review (the slimmer one)

- **Every file checked**; every doubt read or tested.
- **Blind second run on a sample:** 15 cards (5 per batch, seeded), isolated copies with all 15
  removed. 12 identical; of 3 differences, 2 are equivalent (Ruthless Disposal's two targets,
  Regal Sliver's Slivers) and 1 is a second-run error (Skoa's Grandeur works from the
  battlefield, not the hand).
- **Blocked in review (2), each on a new gap that also names a pooled card with the same flaw:**
  - Brilliance Unleashed: "return it to the battlefield and it's a 3/3 Robot artifact creature"
    applies as it enters (611.2e); writing it as a move then an effect applies it after, so
    enters triggers miss it. Gap `prose/enters-with-characteristics` (39 corpus cards); the
    pool's Grimoire of the Dead shares it.
  - Rune of Protection: Black: "a black source of your choice" may be any object referred to by
    an object on the stack (a creature that died with its damage trigger waiting), 609.7a; the
    choice offered permanents and spells only. Gap `prose/choose-damage-source` (65); the pool's
    Circle of Protection: Red shares it.
- **Tested:** a mana ability that also deals damage (Talisman of Progress) deals it at once.
- **Read as sound:** Mirkwood Trapper's "if they aren't attacking you" (an attack on your
  planeswalker isn't one on you), Innocent Traveler's opponents choosing in turn order then
  sacrificing together (its ruling), Dawnbreak Reclaimer.

## Gaps

4 new: choose-damage-source (65), enters-with-characteristics (39), targets-from-single-zone
(27), set-base-power (12). Two registered patterns were too narrow and are widened:
nth-event-each-turn-trigger now counts "draw your second card each turn" (172 cards),
put-counter-as-cost counts "on a creature you control" (10).

## The random games hung (found by the gate)

The new cards made the gate's random games stop finishing; three causes, all fixed:
- **A kernel defect:** a mana ability whose source's own {T} was still to be paid was offered
  during that payment (Mossfire Valley's "{1}, {T}: Add {R}{G}" paying its own {1}), leaving the
  cost unpayable. Such a source is no longer offered.
- **Projection cost:** with hundreds of "until end of turn" effects (a free ability activated
  over and over), the layers re-took every recorded effect at each pick (cubic). Effects from a
  resolved spell or ability have a fixed set and values (611.2c), so they are taken once per
  layer; the result is unchanged and the bench rose to 105%.
- **The random agent:** with a "{0}:" ability it added to the stack faster than both players'
  passes resolved it; it now passes 3 times in 4 with a nonempty stack, and cancels rarely.
- **Hangs now fail fast:** a random game past `MAX_DECISIONS` (100,000) fails at once, naming
  its seed, instead of running to the gate's timeout.
