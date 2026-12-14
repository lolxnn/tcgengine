# Very problematic cards

Cards left out on purpose: each would need machinery of its own that no other card needs, or
that reaches outside one game. They aren't gaps to close set by set; they're decisions, revisited
only on purpose. A set's status page counts them as not playable.

| Card | Oracle id | Why | Rules |
|---|---|---|---|
| Karn Liberated | `0ca233f4-1b7f-4807-ab6e-2b1f5439b3db` | −14 restarts the game, carrying cards exiled with Karn into the new game: a game that ends and begins again with state kept across, which nothing else in the engine models. | 728 |
| Shahrazad | — | A subgame played with the players' libraries, inside the game; also outside the corpus scope (`SCOPE` in `scripts/corpus.py`, `game:paper (legal:vintage OR restricted:vintage)`, excludes it). | 730 |
| Bludgeon Brawl | `a9aa3bc7-db5a-4792-a53a-40acb6ca4b20` | Turns every noncreature, non-Equipment artifact into an Equipment with its own equip {X} and "+X/+0", X each artifact's mana value: a granted keyword cost and bonus per object, for one card. | 301.5 |
| Dungeon cards (68: venture into the dungeon, the initiative, completing a dungeon) | `quarantine/dungeons` in `cards/gaps.tsv` | Quarantined by the owner (2026-11-20). Dungeons are cards from outside the game, in the command zone, with a venture marker and room abilities (309); the initiative is the Undercity dungeon (727). | 309, 701.49, 727 |
| All "sticker" and "attraction" cards | — | They are not cards in the engine's sense, and they are not in the corpus. | — |
| Cards that refer to stickers, ticket counters or attractions (14) | `quarantine/stickers` in `cards/gaps.tsv` | They follow the row above: what they refer to is out of scope (census r2, Croakid Amphibonaut). | 123 |
| Digital-only mechanics: seek and conjure (Jukai Liberator, Wingsteed Trainer) | `prose/seek`, `prose/conjure` in `cards/gaps.tsv` | Quarantined by the owner (2026-11-23). Printed for digital play (Alchemy) with no rule in the Comprehensive Rules; outside the paper scope. | — |