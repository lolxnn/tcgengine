# Session report: 2026-11-24 (third), the Aura defects, mentor, afterlife

From commit `1a557928`.

## Engine defects fixed

The four Aura defects of the bestow batch; each had a failing harness test first
(`k9_pieces.rs`).

- **707.10**: a copy of an Aura spell didn't enchant its target: the target was looked up in the
  event log, where a copy has none. It is read from the stack data now.
- **608.3c, 603.6a**: a resolving Aura was attached after it entered, so enters triggers didn't see
  it attached. The attachment is a companion of the move now.
- **702.26g, 702.26h**: what is attached to a permanent phases out with it, and phases in with it
  only (`PhaseOut.with`, `phased_with`).
- **613.8a**: "you control enchanted creature" now depends on a change of its Aura's control.

## Pieces built

Mentor (702.134) and afterlife (702.135), prelude keywords. 31 cards looked at: 26 converted,
5 blocked: Wojek Bodyguard (`prose/cant-attack-alone`), Ordruun Mentor
(`prose/attacking-a-given-player`), Legion Warboss (new `prose/duration-this-combat`), Aegis of the
Legion (new `prose/mentors-trigger`, `prose/shield-counters`), Tithe Taker (new
`prose/activated-ability-cost-increase`). Iroh and Impetuous Protege stay blocked by other pieces
and weren't attempted.

## Not tested

- Phasing: a phased-out host whose owner leaves the game (its attachments then phase in alone).
- Permanents leaving combat as they phase out (506.4) wasn't looked at.

## Note

The XMage ratchet failed on three tests that weren't in this machine's older XMage clone. Pull
`target/xmage/repo` and rerun `scripts/xmage-import.py` when a test is "not in the report".
