# Session report: 2026-11-24 (ninth), the bench settled, blind conversion of risky cards

From commit `95f12d94`.

## Bench

Interleaved on one machine: the baseline's commit `11f12d8c` (2026-11-21) mean 9,601 decisions/s, `21cfcc91`
(end of 2026-11-22) 9,047, today's head 8,857; in a second interleaved run `1a557928` 8,910 and
`95f12d94` 8,928. So not the hardware, and nothing measurable from this session's commits.

## Blind second conversion of risky cards

555 unchecked cards are in a class where a mistake is likely (delayed triggers, several players acting,
restricted mana, replacements of entering, searches, turn history, last known information, another player
choosing). 100 were converted again: the 59 in two or more classes, 41 more with a delayed trigger. Same
method as the random sample. One agent saw a line of Intellect Devourer's original, one saw lines of Chancellor
of the Tangle's and Library of Lat-Nam's.

45 identical, 53 different, 2 not written by the agents (Witch-king of Angmar, Venser the Sojourner: ours were
read and stand). **7 of ours wrong**:

| Card | Mistake | Elsewhere |
|---|---|---|
| Cryptek | moved the dead creature by its old identity: nothing happened | Athreos, Shroud-Veiled (both triggers) |
| Identity Thief | copied a creature already exiled: never became a copy | none |
| Mimic Vat | "if you do" not checked | not searched |
| S.S. Botany Bay | opponents exiled one at a time | none |
| Fortune, Loyal Steed | a saddler that is no longer a creature | none |
| Kroxa | discards and life loss at once, not "then" | Entropic Battlecruiser (in the sample too), Incendiary Command, Molten Psyche (in the sample) |
| Entropic Battlecruiser | the same | |

And a **sacrifice** mistake, seen from Kav Landseeker: a delayed "sacrifice it" also worked on a permanent another
player controls (701.21a). 15 cards were fixed, some of them in the sample and alike in both conversions;
`(sacrifice this)` now needs control in the kernel.

So the rate in the risky classes is about the random one (7 and 6 of 100), not higher; but these mistakes were
heavier (three cards did nothing at all, with Athreos), and the pool search found as many again.

New lint rules: `dead-binding` (found Athreos), `delayed-sacrifice`; `one-at-a-time` covers "exiles".
Tests: `cryptek_and_mimic_vat`, `identity_thief_copies_copiable_values`, `sacrifice_this_needs_control`,
`kroxa_discards`. Athreos, Botany Bay, Fortune, Entropic, Incendiary Command, Molten Psyche and the 15 have none.

## Auto-pay

The gate failed twice on `auto_pass_stops_are_predictable` (an answer of 1.13 s the first time, limit 1 s; 262 ms
alone, "cast Darkslick Drake"). The limit stayed; auto-pay's look-ahead asks what each source makes once, not at
every step, each time on a copy of the game: under 60 ms.
