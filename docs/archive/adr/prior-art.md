# Prior art: how existing MTG engines model rules and cards

Research notes for the kernel redesign (see `architecture-review-wave3.md`). Web research only;
no project source was fetched.

## MTG Arena (Wizards): thin rules kernel plus card rules that edit "whiteboards"

Source: WotC developer blog "On Whiteboards, Naps, and Living Breakthrough"; a WotC developer's
Reddit comments.

- **Split.** The Game Rules Engine (C++ plus CLIPS) knows only the basic rules of Magic, not what
  cards do. The Game Rules Parser (Python) turns English rules text into CLIPS rules. About 80%
  of new cards work automatically; the rest need parser changes ("much of our rules engine code
  is machine-generated … NLP to interpret the English words on the card").
- **The whiteboard model.** The engine writes pending work to a whiteboard (the to-do list of a
  resolving spell, the list of available actions for the player with priority), "takes a nap",
  and card rules edit that list. The engine "neither knows nor cares how many CLIPS rules came
  along". Examples:
  - indestructible *erases* a Destroy entry;
  - Unearth *replaces* Destroy with Exile;
  - shield counters *replace* destruction with removing a counter;
  - Meddling Mage *removes* entries from the available-actions list;
  - Yawgmoth's Will *adds* entries.

  Rules don't need to know about each other: "if each of them generates well-behaved CLIPS
  rules, they all work together seamlessly."
- **Durations as notes.** Living Breakthrough posts notes ("caster, mana value") that a rule
  clears at the start of a turn. The available-actions rule crosses off forbidden casts, and the
  X-choice rule forbids X values that would produce a forbidden total.
- **Pitfalls they hit:**
  - recording an object ID instead of the *value* (a permanent kept its ID moving zones, so the
    recorded mana value changed);
  - X spells (mana value depends on X);
  - a back face that can never be in a hand;
  - free casting (X = 0);
  - needing new UI message formats for new choice kinds.

## Forge: card-driven development with a parameter script language

Sources: Forge wiki "Card scripting API", "Replacements"; slightlymagic.net threads 2009–2016.

- Cards are text scripts with parameter lines: `A:` abilities, `T:` triggers, `S:` statics,
  `R:` replacements keyed by event type, plus SVars. Behavior lives in Java effect classes
  selected by parameters.
- Statics and replacements grew as separate systems ("prevention and replacement effects likely
  need their own factory"). Replacement handling was retrofitted: early versions had none, and
  later refactors noted that the code calling the replacement handler had to be rewritten.
- Some keyword-like rules are still hardcoded, "not truly keywords rules-wise", and slated to
  become static abilities. Development is release-driven: each set means implementing its cards.

## XMage: one Java class per card, event-driven

Sources: secondary descriptions (no official architecture doc found).

- Around 31k card class files. The engine is built on events (600+ `GameEvent` types),
  `TriggeredAbility`, `Watcher`s, `ContinuousEffect` in layers, and `ReplacementEffect`s that
  modify events before they happen.
- Correct and complete in practice, but behavior is per-card code: the "vocabulary gap" is
  closed by writing Java, which is what our §10.7 escape hatch tries to keep rare.

## "Rules text is a programming language" efforts

Sources: slightlymagic.net ("Formal grammar for Magic templating", "Verse", "Ability Text Grammar
Induction"); Demystify (ANTLR parser); Ironsmith (Rust engine).

- Recurring thesis: Oracle text is a constrained formal language, not free English. A grammar
  (PEG/ANTLR, or one induced from the card corpus) can drive the engine directly.
- Known wall (WotC dev): "the rules rely a lot on English grammar; beyond simpler cards you'll
  quickly run into a wall writing your own card grammar."
- One recent engine checks a compiled card by rendering it back to text and comparing it with
  the original (semantic similarity).

---

## What this means for us

1. **The whiteboard model generalizes our finding 1, and it's the core idea to adopt.** The
   kernel should know only the base rules and expose a few **whiteboards** that card rules edit:
   - **proposed events**: replacement and prevention (614–616); a rule erases, replaces or
     modifies an entry (indestructible, regeneration, "exile instead", prevention, enters
     tapped / with counters);
   - **legal actions**: restrictions and permissions (can't cast, can't attack/block, may play
     from graveyard, extra land drop, Living Breakthrough);
   - **characteristics**: continuous effects in layers (613);
   - **costs being determined**: increases, reductions, additional and alternative costs
     (601.2f);
   - **turn structure**: TurnPlan edits (skip, extra turn/phase/step).

   Every static ability is then "a rule that edits one whiteboard". That unifies what Forge
   built as separate systems and XMage as per-card classes. Our P10/P11 incrementality still
   applies: rules are indexed by whiteboard and event kind, and each index has an oracle.
2. **One-shot effects stay programs.** Arena's to-do list for a resolving spell is our resumable
   VM (finding 2). Its entries are proposed events that the whiteboard rules edit. Named results
   in the IR must capture **values, not object IDs**, when the card means a value (Arena's
   mana-value bug; our 400.7 handling already gives new IDs on zone changes).
3. **Text → behavior: our pipeline is the novel part.** Arena uses a hand-written NLP parser
   (80/20 automatic). We use an LLM to write a typed IR, a compiler with type checks, the
   capability gate and random-play coverage. Missing piece: a **renderer from IR back to
   Oracle-style text**, used as a verifier. A converted card whose rendered text doesn't match
   its Oracle text (exactly, modulo templating) is flagged for review. This closes the gap that
   type checks can't: a well-typed card that means something else.
4. **Avoid Forge's trajectory.** Don't let replacement, static and rule-modifying effects grow as
   separate mechanisms retrofitted per release. Avoid XMage's: keep per-card code exceptional
   and tracked.

## Sources

- https://magic.wizards.com/en/news/mtg-arena/on-whiteboards-naps-and-living-breakthrough
- https://en.wikipedia.org/wiki/Magic:_The_Gathering_Arena
- https://devtrackers.gg/magic-arena/reddit?page=14
- https://github.com/Card-Forge/forge/wiki/Card-scripting-API
- https://github.com/Card-Forge/forge/wiki/Replacements
- https://www.slightlymagic.net/forum/viewtopic.php?p=15493
- https://www.slightlymagic.net/forum/viewtopic.php?p=207033
- https://www.slightlymagic.net/forum/viewtopic.php?p=36257
- https://www.slightlymagic.net/forum/viewtopic.php?p=180352
- https://www.slightlymagic.net/forum/viewtopic.php?p=32943
- https://github.com/Fulmene/demystify
- https://hn.jakechampion.name/reader/https://github.com/chiplis/ironsmith
- https://pkg.go.dev/github.com/benprew/mage-go
