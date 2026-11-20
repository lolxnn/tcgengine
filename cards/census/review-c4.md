# Census slice c4: review (2026-11-20)

The fourth 60 of the seeded shuffle (seed 20261120, offset 180). The first conversion wrote 34
cards with 476k tokens (about 14,000 per card); all 34 are accepted, one corrected in review
(Edgar Markov). The brief named the constructs built after c3.

## 1. Blind second conversion, compared by compiled IR

Sonnet, isolated copies (`scripts/census-blind.py`), 272k tokens.

| Batch | Compared | Identical | Different | Not written by the second run |
|---|---:|---:|---:|---:|
| c4-01 | 10 | 5 | 5 | 1 (Vhal) |
| c4-02 | 12 | 6 | 6 | 0 |
| c4-03 | 11 | 7 | 4 | 0 |

**In every difference the first conversion is right:**
- **Equivalent (10):** Biowaste Blob, Kamber, Majestic Genesis, Ryan Sinclair, Reyhan, Splinter,
  Lord Windgrace, Siege-Gang Lieutenant, Command Beacon, Tavern Brawler.
- **Errors of the second run (5):**
  - Atreus, Ob Nixilis and Edgar Markov: losses, damage or counters one at a time instead of at
    once.
  - Alharu: counters one creature at a time.
  - Sivriss: "sacrifice another creature or an artifact" without "you control".
- **Vhal:** the second run couldn't write it; the first conversion's restriction (not for a spell
  from your hand) was read and is sound.

**Both runs missed one thing:** Edgar Markov's eminence is an intervening if ("if Edgar is in the
command zone or on the battlefield", 603.4), checked again on resolution. Corrected.

## 2. Doubts, and what they found

Tests in `crates/tcg-harness/tests/it/census_c1.rs` (the census doubts file).

- **A kernel defect: an emblem's activated ability was never offered.** Activations were listed
  from the battlefield, graveyards and hands only, so Ob Nixilis of the Black Oath's emblem did
  nothing (and no `:zone command` activated ability could work). The command zone is now listed:
  an emblem's abilities function there by default (114.4).
- **Dualcast, tested:** the second spell each turn costs {2} less and the third doesn't
  (Alisaie; Acolyte of Bahamut uses the same reading).
- Read as sound: Ob Nixilis's "life lost this way" (the drop in the opponents' total), Far
  Traveler's return under its owner's control, Vhal's restriction.

## 3. Found by the conversion agents

- **Prelude:** Blood and Junk token verbs (`create-blood`, `create-junk`; IR identical to the
  inline tokens they replace).
- **Too-narrow gap patterns:** `prose/repeat-action-n-times` misses "copy it for each time you've
  cast your commander"; `prose/spells-you-cast-have-cost-keyword` misses replicate.
- Burakos is writable but card-shaped (4 nested ifs over 15 counts): `prose/party-size` (42
  corpus cards) wants a prelude selector.
- Agents shared the session scratchpad and overwrote one another's helper scripts; second runs
  were told to keep theirs in their own output directory.

## 4. Result

34 cards accepted. 13 new gaps are merged into `cards/gaps.tsv`; the largest by corpus count are
attacks-alone (85, exalted's own trigger among them), party-size (42) and completed-dungeon (15).
