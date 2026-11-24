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
