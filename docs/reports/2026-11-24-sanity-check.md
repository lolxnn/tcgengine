# Session report: 2026-11-24 (sixth), sanity check of the last sessions

From commit `2dd480d0`.

## What was checked

- 24 random cards converted since 2026-11-21, read against their Oracle text: 23 looked right. Too few to
  exclude a silent error rate of about 10%.
- Of 2,109 cards added since 2026-11-21, 531 (25%) are named in a passing XMage test; of all 3,947 card
  files 737 (19%). Being named isn't being exercised.
- Probe tests of things earlier reports called untested or unchecked. Not of This World, prototype under
  "you may play" and Phyrexian mana with any-color spending passed.

## Defects found and fixed

- **712.8b**: a modal double-faced card cast as its back face from exile or the command zone entered as its
  front face, for the back face's cost. Commit `2dd480d0` made it reachable through "you may play that
  card" without a test; the line itself is older (free casts from exile). Test
  `may_play_back_face_and_prototype` (exile, and cast free; the command zone has no test).
- **506.4, 702.26b**: a phased-out creature stayed in combat and dealt damage.
- **506.4**: a creature whose controller changed stayed in combat. Found by the test written for phasing.
  Test `phasing_out_and_control_change_leave_combat`.
- **701.23a**: six cards searched a library past "can't search" (Arachnus Spinner, Ajani's Aid, Cranial
  Extraction, Memoricide, Surgical Extraction, Test of Talents). Test
  `cant_search_the_library_of_several_zones`, on Surgical Extraction.

## Registry

14 entries of open rows naming a playable card were removed.

## Lesson

The gate was green with each of these. A path opened without a test of its own was wrong at the first
probe: don't push one.
