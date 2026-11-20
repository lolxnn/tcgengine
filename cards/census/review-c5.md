# Census slice c5: review (2026-11-20)

The fifth 60 of the seeded shuffle (seed 20261120, offset 240). The first conversion wrote 41
cards with 427k tokens (about 10,400 per card). One more, Geode Golem, was blocked on a kernel
defect, fixed in review, so 42 are accepted. Inalla was corrected in review; Esior was checked
against a ruling and kept.

## 1. Blind second conversion, compared by compiled IR

Sonnet, isolated copies, 260k tokens.

| Batch | Compared | Identical | Different | Not written by the second run |
|---|---:|---:|---:|---:|
| c5-01 | 15 | 10 | 5 | 0 |
| c5-02 | 12 | 8 | 4 | 0 |
| c5-03 | 15 | 13 | 2 | 0 |

**In every difference the first conversion is right:**
- **Equivalent (7):** Campfire, Bane's Contingency, Bebop, Search for Dagger, Keskit, Geode
  Golem, Vexilus Praetor (both protect from everything; the first form is tested).
- **Errors of the second run (4):**
  - Commodore Guff, Endless Ranks of HYDRA, Jared Carthalion: damage, tokens or counters one at
    a time instead of at once.
  - Esior: "commanders you control" counted a commander spell on the stack. The ruling on
    Bane's Contingency (2022-06-10) says it means a permanent on the battlefield. I first took
    the second reading, then reverted it on that ruling.

## 2. Doubts, and what they found

Tests in `crates/tcg-harness/tests/it/census_c1.rs` and `commander.rs`.

- **A kernel defect: a free cast paid no commander tax** and skipped cost increases. A cast
  "without paying its mana cost" (an alternative cost of {0}) never had its total cost computed;
  118.9d and 903.8 apply the tax and increases to it. Found by the agent converting Geode Golem,
  which is now accepted. This affected every free cast in the pool when an increase applied
  (Thalia-like effects).
- **Protection from everything on a permanent works** (`(protection any)`): tested against
  targeting and damage; the CR note for 702.16j is updated.
- **Inalla's eminence** lacked its intervening if, as Edgar Markov's did in c4. Corrected.
- Read as sound: Inalla's token copy of a Wizard that has left (it falls back to last known
  information), Silas Renn's permission, Vanguard of the Restless's graveyard trigger.

## 3. Found by the conversion agents

- **Prelude:** `exchange-control` (701.12a-b, 33 corpus cards), with a test.
- **`mill` has no mill cause** in the prelude, so a card that mills with it doesn't set off "mill"
  triggers; several cards write `:cause mill` by hand (a follow-up: give the verb the cause).
- A second run's command naming `cards/oracle` was denied by the permission classifier before it
  ran: the isolation held.

## 4. Result

42 cards accepted. 5 new gaps are merged into `cards/gaps.tsv`, one built here
(cost-increases-on-free-cast). The largest open ones are activate-ability-trigger (36) and
unattach-non-attachment-permanent (20).
