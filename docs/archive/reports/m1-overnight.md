# M1 overnight: ten constructs, measured

*2026-11-20, 02:14–03:20 CET, unattended. Phase M1 of `docs/archive/plans/k9-all-cards.md`: build about
ten constructs the K9 way, retry the probe cards they unblock, and record what each cost. The
per-construct data is in `cards/ledger.tsv`; the tests are in
`crates/tcg-harness/tests/it/m1_constructs.rs`. Fifteen local commits (with this report), none pushed.*

## 1. Result in one paragraph

All ten constructs were built, plus the monarch (stretch) and a saga spike (an ignored failing
test). Every commit passed the full gate: 150 random games, clippy, the CR check, golden native ==
wasm, and the bench at 83–90% of the other computer's baseline (normal on this machine). The work
took **53 minutes of wall-clock time for the ten**, 65 minutes including the stretch items and the
retries. No existing card file changed. No existing test changed, apart from new tests. The golden
hashes did not move: every new state field and symbol is encoded only when present. **26 of the
probe's 183 blocked cards are now playable**: probe A 222 → 231 of 320, probe B 0 → 17 of 85. The
cards with a certain gap fell from 7,045 to 5,448 of the remaining corpus (scripts/certain-gaps.py).
About 1,100 of those 1,597 should now convert with no further construct, by probe B's 69%.

## 2. Per construct

| # | Construct | Kind | Kernel lines | Lang/IR lines | Prelude | Minutes | Probe cards |
|---:|---|---|---:|---:|---:|---:|---|
| 1 | Prowess (702.108) | prelude | 0 | 0 | 5 | 2 | Stormchaser Mage, Bedlam Reveler |
| 2 | Shadow (702.28) | prelude | 0 | 0 | 5 | 1 | Dauthi Marauder, Looter il-Kor |
| 3 | Devoid (702.114) | language | 2 | 12 | 3 | 11* | Dust Stalker |
| 4 | Cycling (702.29) | prelude + kernel | 56 | 0 | 6 | 8 | Migrating Ketradon, Deadshot Minotaur |
| 5 | Kicker (702.33) | kernel + language | 78 | 10 | 4 | 5 | Pincer Spider, Ghitu Amplifier, In Thrall to the Pit |
| 6 | Affinity for artifacts (702.41) | prelude + kernel | 6 | 0 | 7 | 2 | Scale of Chiss-Goria, Into Thin Air, Quicksilver Behemoth |
| 7 | Reflexive triggers (603.12) | kernel + language | 26 | 19 | 0 | 3 | Sylvia Tilly, Sandbender Scavengers |
| 8 | Ward (702.21) | prelude + kernel | 30 | 0 | 7 | 4 | Malfunctioning Holodeck, Hardlight Containment, Ygra |
| 9 | Convoke (702.51) | kernel (payment) | 78 | 0 | 5 | 3 | Meditation Puzzle, Astral Wingspan |
| 10 | Hybrid mana (107.4e) | IR + kernel (cost model) | 256 | 88 | 0 | 9 | Frostburn Weird, Abstract Paintmage, Iron Lad, Warden of the First Tree |
| + | Monarch (726) | kernel + language | 121 | 8 | 0 | 7 | Court of Ambition, Feast of Succession |

\* Devoid's minutes include fixing a latent kernel bug (§4.1).

Lines are changed lines, without tests. Each construct has its own tests (24 new tests in all),
CR annotations and a commit.

## 3. What it means for K9's forecast

**How to read the minutes.** They are my wall-clock time, working without interruption and with
the full project in context. They don't include a human reviewing the diffs. They don't include my
own tokens either: I can't measure them, and that column of the ledger stays empty. Above all, the
ten were chosen as well-specified keywords with clear CR text. **They are the easy end of the
construct distribution.** The forecast's missing number is now bracketed from below, not measured
across the distribution.

**What holds.**
- Composition held. Three of ten were pure prelude definitions or nearly so.
- No construct forced a change to existing cards, and none changed an existing behaviour. Churn
  outside the construct went only to the protocol and play UI, for new decisions (kicker,
  convoke).
- Cost per construct grew with how deep it sits: prelude about 5 lines, a keyword with a kernel
  hook 30–80 lines, the cost model about 350 lines.
- The retry agent spent about 9,700 tokens per card (117,000 for 12). The K8 probe averaged about
  5,800; retries are harder cards with new constructs to find.

**What the next measurement should be.** Repeat M1 on the hard tier, whose effort is still
unknown:
- the saga (§6);
- morph and face-down objects (visibility per object, an invariant per Fable's review);
- adventure, split and modal double-faced layouts (the card file format: the one K9 change that
  can't be undone cheaply);
- crew;
- partner and commander;
- a handful of single-card prose gaps.

The K9 calendar depends on that tier, not on tonight's.

## 4. Defects found

1. **A latent infinite recursion in the kernel, found by the random-game gate.** It predates M1;
   prowess and shadow only changed the random decks enough to expose it. A static ability whose
   condition reads turn history (Foggy Swamp Hunters) is evaluated while the projection is
   computed. Turn history read departed objects through the projection, which evaluated the static
   again, forever.
   - Fixed: departed objects are read by last known information, else by printed
     characteristics, and the projection now guards against re-entry.
   - A regression test overflows the stack on the old kernel. Commit `4db6e80`.
   - **This is the strongest evidence tonight for the random-game gate.**
2. **One defect class, three instances: keyword abilities missing from per-card code paths.**
   - No activated ability could be defined by a keyword (cycling).
   - The castability check ignored a keyword's own cost reduction (affinity).
   - The `pay` statement ran without the program's bindings, so a keyword's cost parameter
     couldn't be paid (ward).

   Each is fixed in general. I audited the remaining walks over a card's printed abilities. They
   look only for spell, enchant and additional-cost abilities, which a keyword can't define today.
   **A future keyword that adds an additional cost would hit the same class.**
3. **Mana costs were added field by field in eight places.** A new symbol kind would have been
   dropped silently in each. They now go through `ManaCost::add`.
4. **The "which hybrid symbol does this mana pay" problem.** A greedy assignment is wrong:
   white put toward {1} strands a green that can't pay {W/B}. Payment is now an exact matching,
   with each spend offered only while one exists.
   - **Bound:** a cost mixing Phyrexian and hybrid symbols would need life payment inside the
     matching. The capability gate rejects it (P1) rather than approximating.
5. **My mistakes.**
   - I recorded Ygra as needing a further construct. The retry agent showed it composes from
     existing forms; the ledger is corrected.
   - **I broke a guardrail once.** A `git commit -am` swept `web/package-lock.json` (your
     uncommitted change) into the saga-spike commit. I noticed immediately and removed it from the
     commit. The file is back to modified-and-uncommitted and byte-identical to how you left it
     (checked with `cmp`). Nothing was pushed.

## 5. Were the agents' gap lists complete?

Of the 26 probe cards whose named gaps were all built tonight, **24 are now playable, and 2 had
gaps their first agent didn't name (8%)**:
- **Expel the Unworthy:** a target restriction that depends on kicking (601.2c). `(kicked)` can't
  enter a target set.
- **Joraga Warcaller:** multikicker (702.33c) and "for each time it was kicked".

The second, blind conversion of six cards I had written matched my compiled IR exactly for five.
For Sandbender Scavengers the agent wrote "you may exile it" as an optional cost, while I wrote it
as an effect whose result is checked. The two behave the same in play, so I count this as a
question of idiom, not a defect: "when you do" follows an action, which favours mine. The agent's
report and doubts are in `docs/archive/reports/m1-retry.json`.

**For the build order:** the unlock counts rest on gap lists that are about 92% complete per card,
so a per-card unlock estimate should be discounted by about that much.

## 6. Saga spike

The test `saga_spike` (ignored) fails today on the unknown form `chapter`. Findings:
- **No card-file format change is needed.** Scryfall's "saga" layout is single-faced. The
  certain-gap detector lists it as a layout, but it is a construct.
- **A chapter needs an identity**, not composition. Composition fails on two counts:
  - 715.2b's condition ("was less than N and became at least N") is about the event, but as an
    intervening "if" it would be rechecked at resolution against a count that may have grown;
  - 704.5s and 715.3c need to know which abilities are chapters.
- **Estimate: about 200 lines plus tests.**

  | Part | Lines |
  |---|---:|
  | `(chapter N BODY…)` compiled to a triggered ability with `opts.chapter = N`, matched in the kernel on lore counters crossing N at trigger time only | 50–70 |
  | The intrinsic "enters with a lore counter" (715.3a) | 10 |
  | The turn-based action at the precombat main phase (715.3c) | 25 |
  | The state-based action with the final chapter number and the "chapter ability on the stack" exception (704.5s) | 30–40 |
  | IR and compiler | 40 |

  That is comparable to kicker plus convoke. Read ahead (702.155) is separate.
- Of the 194 sagas, 174 have it as their only certain gap. The spike card itself would still need
  keyword counters (122.1b) after chapters, which matches its probe record.

## 7. Decisions waiting for you

1. **Push.** Tonight's 15 commits and the earlier local ones (since `33ea236`) are not on GitHub.
2. **Register the three new gaps** in `cards/gaps.tsv`: `prose/kicker-dependent-target`,
   `prose/multikicker` and `prose/times-kicked`. I left the registry untouched.
3. **Predicate parameters for keywords.** Keyword parameters are runtime values, so a keyword
   can't take a card predicate. That is why the following are card compositions or per-variant
   keywords tonight:
   - affinity "for [text]", beyond artifacts (36 of 76);
   - typecycling;
   - ward with non-mana costs.

   A compile-time predicate parameter would fold each into one keyword; the certain-gap detector
   then counts them correctly ("affinity" still shows 76). It is a language-design choice, so it's
   yours.
4. **Next M1 batch from the hard tier** (§3), the saga first (§6).
5. **Monarch's no-source abilities use a sentinel object id.** Nothing reads it today; the play UI
   shows them under card 0's name. A proper "no source" in the view is a small follow-up.

## 8. Follow-up (2026-11-20, day): the saga, and two more latent defects

After the report, with the owner's go-ahead: the three gaps of §5 are registered in
`cards/gaps.tsv` (M1's built gaps marked `built`), and the saga construct is built.

- **The saga (715) took 13 minutes and about 200 lines**, as §6 estimated:
  - `(chapter N… BODY…)` compiles to a lore-counter trigger marked with its chapter number;
  - the crossing is judged at trigger time only;
  - the compiler adds the 715.3a replacement unless the card has read ahead;
  - the kernel has the 715.3c turn-based action and the 704.5s state-based action.

  The `saga` layout is now modelled in the certain-gap detector: the cards with a certain gap
  fell from 5,448 to 5,274. Read ahead (702.155) remains a gap.
- **Two latent kernel defects, both older than M1, found by the saga's tests.** Each has a
  regression test that fails on the old code.
  1. **No `counters-put` trigger ever triggered.** Trigger matching had no case for counters
     being put, so Generous Pup's ability compiled and never fired. Counters given to a permanent
     as it enters (122.6) are now matched against the permanent it became.
  2. **Target sets that name a trigger's bindings had no candidates.** The choice of targets
     evaluated the set without the bindings, which only the resolution check had. Blind Zealot
     ("target creature that player controls") and Arm with Aether have been removed from the
     stack every time they triggered.
- **The gap-list check, once more.** Of the four saga probe cards, only The Sea Devils had the
  saga as its sole named gap. It also needed a gap its agent didn't name: a delayed trigger with
  a target, now built. It is playable.
- **What this adds to §4.** Two of the three defect classes found by M1 are inert vocabulary:
  forms that compile and silently do nothing. A per-construct check that each compiled pattern
  kind and target form can fire at least once would have caught both. It is a cheap gate to add
  before the census.

## 9. The hard tier (2026-11-20, day)

The next measurement §3 asked for: the constructs expected to be hard. All built, each with a
failing test first, CR notes, the full gate and one commit.

| Construct | Kind | Engine lines | Minutes | Corpus cards it was the only certain gap of |
|---|---|---:|---:|---:|
| Trigger-kind gate | kernel (check) | 60 | 8 | (a guard, no cards) |
| Ward with any cost (cost parameters) | language + kernel | 82 | 10 | part of ward's 139 |
| Crew | prelude + kernel (cost) | 111 | 8 | 162 |
| Morph, megamorph | kernel (face-down objects) | 179 | 14 | 184 |
| Disguise, manifest, cloak | kernel + language | 137 | 6 | 43, 28, 8 |
| Adventurer cards | card format + kernel | 205 | 12 | 148 |
| Modal double-faced cards | card format + kernel | 131 | 5 | 95 |
| Split cards (not Rooms) | card format + kernel | 147 | 5 | 74 |

**What it says.**
- **The hard tier was hard in design, not in size.** Each construct took 100–200 lines and under
  a quarter of an hour once its design was clear. The time went into reading the rules for the
  design: which choices happen before a card moves, what is hidden from whom, which face an object
  has where.
- **Cost is still bracketed from below.** These are my minutes with the whole project in context.
  The constructs ahead are the long tail of single-card templates, not more of these.
- **The card format grew additively.** Adventure, modal and split cards are new forms beside
  `(back-face …)`; no existing card file changed. Card files changed only to adopt a parameterised
  keyword: three affinity cards.

**Defects found, all older than today, each now with a regression test.**
1. **Silent vocabulary, again.**
   - No `counters-put` trigger ever fired.
   - Target sets naming a trigger's bindings had no candidates (Blind Zealot, Arm with Aether).
   - `tokens-created` triggers had no case.

   The trigger-kind gate now makes that class impossible for trigger patterns: an unmatched kind
   marks the card unplayable.
2. **The keyword-arguments class, a fourth instance.** The castability check evaluated a keyword's
   cost reductions without its arguments.
3. **An unaffordable optional payment was still offered** (118.3), for mana ward too.
4. **Mana value always read the front face.** That is right only for a nonmodal card back face up
   (712.6d).
5. **The corpus store's "we play this card" flag was stale between rebuilds,** so the certain-gap
   detector kept counting built keyword actions as gaps. It is now recomputed at load.

**Process notes.**
- **The bench was re-recorded on this machine** (the old baseline was another computer's), on a
  frozen card pool, so new cards no longer change what it measures.
- **I committed twice with something out of date** (a gate failure pushed once; a script changed
  after its gate run once). Commits now follow the gate's exit code only.

**Remaining from §3: partner and commander.** These aren't card constructs but the Commander
format (903): the command zone as a starting zone, commander tax, color identity, commander damage,
and the partner pairing rules. It is a decision about what the engine's setup supports.
