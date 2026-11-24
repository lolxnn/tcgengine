# Session report: 2026-11-24 (tenth), form tests and the rest of the risky cards

From commit `eead3850`.

## Form tests

Five agents wrote 366 harness tests of the language's forms (`crates/tcg-harness/tests/it/forms_1..5.rs`), the
expected result derived from the rules first. 121 failed on defects of the engine. Fixed in this session so far:
the 30 of expressions and predicates, the main one **608.2i**: turn history (`this-turn`, `last-turn`, `:nth`)
was judged as things are now, so "if you attacked this turn" forgot an attacker that had died. What an event's
objects were is remembered with the event, for the kinds some card looks back at (`CardDb::looks_back`); events
of an undone action don't count (734.1). The others are marked `ignore` with their reason.

## Blind conversion of the remaining 456 risky cards

Seventeen blind batches, ten judges. 248 identical, 203 different, 5 not written; every difference was judged against the rules, many by running a
scenario, and each mistake's pattern was searched for in the pool. 80 cards were corrected in this commit. Some did
nothing at all or the wrong thing: Psychic Miasma, Break the Spell, Death's Caress, Lethal Throwdown, Pitchstone
Wall, Undead Alchemist, Pillar of Flame; Doubling Chant could crash the engine. `k9_cards.rs` tests five; the others
compile and were read.

Waiting on engine work (four fixers, notes kept in the session): Heart-Shaped Herb and God-Pharaoh's Gift (a payment
during resolution binds nothing), Amped Raptor, Grist and Prized Amalgam (`cast-from` of a permanent is always
false), Planar Void (a "from anywhere" trigger looks back), Court of Ambition, Osseous Sticktwister, Sorcerous
Squall and its kin, token copies of copies, Kira Nerys. Until then they play wrong.

Not expressible: "that player" of an entering object whose controller has since changed (Archaeomancer's Map, Blood
Seeker, Suture Priest, Invader Parasite, Polluted Bonds, Tunnel Ignus, Manabarbs); a play permission at a cost for every
face (Dauthi Voidwalker, Fallen Shinobi, Mind's Desire, Extract Power: no Adventure or land back face); 707.9e
(Spark Double, Altered Ego).

## The rest, the same evening

The four fixers' patches were reviewed and merged one at a time, each with its own gate: `b89a2033` (verbs),
`989e5646` (costs, casting), `44e22c0b` (layers, copies, combat requirements), `92f1c54b` (triggers, replacements).
**All 121 form defects are fixed and their tests run.** Then, with tests: a "from anywhere" trigger no longer looks
back (603.6c: Planar Void, Dread, Hostility, Purity, the Eldrazi), a permanent knows where its spell was cast from
(Grist, Prized Amalgam, Amped Raptor), a copied replacement isn't mistaken for the copier's own (707.9e),
`same-name-as` reads a whole set.

The cards listed above as waiting are right now, except those under "Not expressible". Library of Leng's
"an effect causes you to discard" and Kira Nerys's "enters tapped and attacking" use the new `:effect` and
`(modify attacking)`.

Still open: 104.3f; 506.3a for `(move … :attacking)` and tokens; 506.4d; `some-player` over players who left
(Mindbreak Trap); an `instead`'s other events are batches of their own; as-enters `choose` offers the entering
object (614.13a); `:while (holds …)` and phasing (702.26f); freerunning can now be built.
