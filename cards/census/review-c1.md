# Census slice c1: review (2026-11-20)

The 33 cards the first conversion wrote were checked before acceptance (the K9 rule: attempting
is separate from accepting).

## 1. Blind second conversion, compared by compiled IR

The second run used a different model (Sonnet) and a reworded brief, and wrote to
`target/census-dup/`. It cost 260k tokens for 33 cards.

| Batch | Cards | Identical IR | Different | Not written by the second run |
|---|---:|---:|---:|---:|
| c1-01 | 9 | 2 | 6 | 1 (Nyssa: refused, see §2) |
| c1-02 | 10 | 5 | 5 | 0 |
| c1-03 | 14 | 12 | 2 | 0 |

Each of the 13 differences was read; **in every one the first conversion is right**:
- **Idiom only (7):**
  - Loyal Subordinate and W'Kabi: `exists` against `count > 0`.
  - Nadier: `(power x)` against `(power this)` for the leaving card.
  - Gut and Cloudkill: the order inside `and`, the set written two ways.
  - Numa: X capped at what can be paid; the payment is optional either way.
  - Janice Rand: the order of two moves, the first following the card's text.
- **Errors of the second run (6):**
  - Vivi's Persistence: added "controlled by you" to "your commander" (owned is right).
  - Livaan: X left live in the effect instead of fixed on resolution (608.2h).
  - Ich-Tekik: counters put in two steps instead of at once.
  - Pako: top cards exiled one player at a time instead of at once.
  - Next of Kin: the Aura attached to the card's hand object, not the permanent it became, with no
    check the creature is still there.
  - Yannik: counters put even if nothing was exiled ("when you do" missed).

## 2. The first run's doubts, as tests

`crates/tcg-harness/tests/it/census_c1.rs`:
- **Master Chef's granted counters reach the entering commander:** confirmed (614.12).
- **W'Kabi's "one or more commanders attack" triggers once per declaration:** confirmed.
- **Jyoti's X is its last known power after it leaves:** confirmed (608.2h).
- **Nyssa of Traken: a defect.** `(target … :up-to n)` with a computed `n` was silently compiled as
  exactly one target. The compiler now refuses a computed target count. Nyssa is blocked on the
  new gap `prose/computed-target-count` (59 corpus cards), and the second run refused it
  independently.

## 3. Result

32 cards accepted. Nyssa of Traken was removed, then restored once computed target counts were built (§2), with a test: 33.
