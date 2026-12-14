# Principles {#principles}

Status: **Built** (as policy; each rule says what holds it), written from `CLAUDE.md`, `docs/ROADMAP.md`, the skill
`card-conversion` and the code on 2026-12-14.

The standing rules of the project and why each exists. They outlive any plan (`docs/MASTER_PLAN.md` says what is being
worked on; `docs/ROADMAP.md` where the project is). Most are policy, and a policy that nothing enforces is a wish: each
section names what holds it (the compiler, the kernel's capability gate, the commit gate, review) and where it is only
review. Where slice 1 already states a rule with its mechanism, this file points there and adds only the reason.

| Rule | Section |
|---|---|
| Never approximate a card | `principles.never-approximate` |
| Composition over vocabulary | `principles.composition` |
| Fix classes, not cards | `principles.classes` |
| The engine is n-player | `principles.n-players` |
| Determinism; limits end games in a draw | `principles.determinism` |
| Rule numbers come from the CR | `principles.cr` |
| XMage is an outside check, not the specification | `principles.xmage` |
| Calibration, not accuracy | `principles.calibration` |
| Design decisions are the owner's | `principles.owner` |
| How work is ordered | `principles.ordering` |
| Second code paths, unrecorded facts, global assumptions | `principles.defects` |

## Never approximate a card {#principles.never-approximate}

Status: **Built**: the compiler's checks (`language.compiler.checks`), the capability gate (`engine.db.gate`); the
conversion rule itself is policy (skill `card-conversion`, section 1 and 13).

If the language cannot say exactly what a card does, the card is **not written**. It is reported blocked, with the id of
its row in `cards/gaps.tsv` (`cards.gaps`), or a proposed new row named after the rules concept.

Why:

- A card that plays almost right is the worst failure the engine has: it spoils a game nobody can tell was spoiled. A
  missing card is visible, countable and listed; a wrong card is silent (`principles.calibration`).
- The engine is for research as much as play. A measurement over a corpus of games is only as good as the cards in it.
- "Approximately right" has no stopping point. Once one card is allowed to be 95% of itself, the next is 90%, and the
  record of which are which does not exist.

The rule is held in three places, one per layer, so a miss in one is caught by the next:

| Layer | What it refuses | Where |
|---|---|---|
| Conversion | a card the author cannot say exactly: no file is written | the author, then review and the blind check (`authoring`) |
| Compiler | a card in which any part could silently mean something other than its text: an unknown option, a binding nothing reads, an unset X, a shape that two readings share | `language.compiler.checks` |
| Kernel | a card that compiles but the kernel has no exact behaviour for: refused at database build, with the rule in the reason | `engine.db.gate` |

A refusal is the *good* outcome of a doubt. The gate is never loosened to make a card pass, and no check is keyed to a
card (`principles.classes`). A prelude definition is not a licence to hide an approximation either: where it implements
less than its rule, its comment says so in those words (`language.prelude.composition`).

Corollary for converters: **state the doubt**. A batch report lists the cards whose reading of the rules the author is not
sure of; a second reviewer reads every one of them (skill `card-conversion`, section 14). Doubts have often been real
engine bugs first reported as one.

## Composition over vocabulary {#principles.composition}

Status: **Built**: `cards/prelude.card`, the compiler. Policy; the ladder is in `language.prelude.composition`.

A card is expressed by composing what exists, then by a prelude definition, then by a new IR construct that is general,
and if none says exactly what the card does, the card is not written. `language.prelude.composition` has the ladder and
what each rung costs; this section is why the ladder exists and how to tell a violation.

Why:

- The kernel knows the rules and no card. Every IR construct is code in the interpreter, the normal form, the hash, the
  projection and the tests; a prelude definition is one macro that costs nothing at runtime.
- A language that grows one construct per card ends as a per-card table in disguise: the card files become data for
  `match card_name`. The corpus is about 32,000 Oracle cards; only a language of a few hundred composable forms can
  say them.
- A construct named after the rules concept (the CR's term) with parameters serves every card with that concept. A construct
  named after a card serves one, and its second user will need a variant.

How to tell:

- A new construct used by exactly one card is a warning sign. Count the corpus before building: 10 or more cards waiting
  is general, 2 to 9 recurring, 1 a one-off (skill `card-conversion`, section 13; the count is the `cards` column of
  `cards/gaps.tsv`).
- A one-off verb is allowed only for an effect that is truly one of a kind (a coin flip, ending the turn). The default
  answer is "compose".
- The construct needs a kernel procedure, a new kind of state or a rule the kernel must enforce: new IR, one
  implementation, cited with its CR rule and annotated with `cargo cr` (`principles.cr`).

## Fix classes, not cards {#principles.classes}

Status: **Built** as policy; **held by review** and one check the author runs: `rg -i` for any card name or gap id
touched must find nothing new under `crates/`. **Designed** (owner, 2026-12-14): a mechanical gate step that refuses a
card name or gap id in new code under `crates/` (`verification.gate.designed`).

A fix lives in the compiler, the kernel or the prelude. It is never keyed to a card name, an Oracle id or a gap id.

Why:

- A defect found in one card is almost always a defect of a *class* of cards (the same sentence, the same form, the same
  rule). A fix keyed to the card repairs the one that was noticed and leaves the class.
- Per-card code defeats the architecture: the kernel "knows the rules but no card" (`engine.*`), the card is data
  (`language.ir.card-file`), and a card's behaviour is a function of its text.
- Experience: after a wrong card is found, the same mistake searched **by shape** found more cards (the first audit found
  five more; a lint per class found two more wrong cards). The class check is how a single finding becomes a rule.

What a class fix looks like, in order: find the shape of the mistake; fix it in the compiler, kernel or prelude; add a
check (a compiler refusal, a lint in `scripts/card-lint.py`, a gate check) when the shape can be seen mechanically; search
the pool for the pattern and repair each card; add a scenario that fails if it comes back (`cards.scenarios`).

A rule of thumb for review: if the diff under `crates/` mentions a card, a set or a gap id, it is wrong. Comments may name
a card as an example of a rule; code and tests of the kernel do not, apart from tests that exercise a real card as data.

## The engine is n-player {#principles.n-players}

Status: **Built**: `setup.rs` (`Options`); see `engine.api.setup`.

No part of the engine may assume two players: not turn order, not "the opponent", not who is asked, not the starting
draw. Multiplayer options (who may be attacked, the Commander variant, a scenario) are **setup data**, never code paths
(`engine.api.setup`). Where a rule really depends on the count (103.5c the free multiplayer mulligan, 103.8a the starting
player's draw), the code reads the count and cites the rule, which is the rule's own wording.

Why:

- Most of the corpus is played in multiplayer. Commander is the owner's reference format (the plan orders work by Commander
  play rank, `principles.ordering`).
- The rules differ for more than two players in places that are easy to forget: "each opponent" is every player but you,
  simultaneous choices go in APNAP order (101.4), a player who loses leaves the game and the others continue (800.4a),
  a draw is "all remaining players lose at once" (104.4a). Each is a place a two-player shortcut gives a wrong game.
- A hidden two-player assumption cannot be found by playing two-player games. So the tests and scenarios use up to eight
  players (`cards.scenarios`: players `A` to `H`), and a card's convert/review checklist has a class `n-player` for the
  error (`cards.verify`).

How it shows in cards: "target opponent", "each other player", "the player to your left" are written with the language's
player sets (`(opponents)`, `(players-from you)`), never by a count; a teammate is neither you nor an opponent
(skill `card-conversion`, section 14).

## Determinism, and limits instead of loop detection {#principles.determinism}

Status: **Built**: `crates/tcg-base` (`engine.foundations`), `engine.api.replay`, `engine.state.limits`.

**A game is a pure function of (card database, setup, commands).** The same seed and the same commands give the same game,
byte for byte, on any machine. The mechanism is in slice 1: the platform-independent base crate with no floats and no
hash-map order (`engine.foundations`), randomness as an event drawn from the state's generator (`engine.events.random`),
and a replay checked by a final hash (`engine.api.replay`).

Why it is a principle and not a detail:

- A bug report, a replay, an online game (every browser runs the same engine) and a regression test all depend on it.
  One nondeterministic path breaks all four at once, and breaks them far from the cause.
- The golden hashes of the test-suite pin it (`verification`). A change that moves a hash is a change to what the engine
  does and is judged as one.

**The engine does not detect loops.** It bounds the game: objects, magnitude of any integer, batches per turn, turns
(`engine.api.limits`). Reaching a bound ends the game as a draw, deterministically, and the draw is a normal outcome in
the log. Why: whether an infinite combo is a "loop" in the rules' sense depends on optional actions and on what each player
could do (104.4b says a loop of mandatory actions is a draw, and "loops that contain an optional action don't result in a
draw"). Deciding that is a research problem; running out of a declared budget is a total, cheap function. The bound ends a
runaway game the same way on every host, without the engine deciding who wins. The CR note on 104.4b records the decision
(2026-11-17: no loop detection; the result, a draw, is the rule's for a mandatory loop).

Corollaries:

- Never read the clock, the host's random source or the order of a hash map in the kernel or the compiler's output.
- Never call the generator outside an event's `apply` (`engine.events.random`).
- A bound that ends the game must be applied through `end_on_limit`; ignoring the `Err` leaves a game running past its
  limit (`engine.state.limits`).

## Rule numbers come from the CR {#principles.cr}

Status: **Built**: `cargo cr` (`tools`), `cargo cr check` in the commit gate.

A rule number is looked up with `cargo cr show RULE --brief` and never written from memory. Rule numbers in this
repository (code comments, tests as `CR:` lines, these documents) are checked mechanically (`cargo cr check`), and the
annotations (`docs/cr/annotations.json`: status and reasoning notes, the code and tests that cite a rule) record what the
engine does about each rule.

Why:

- The Comprehensive Rules are the specification. They are numbered like a statute and renumbered between releases, and a
  number recalled from memory is wrong often enough to cite a different rule with confidence.
- A rule cited next to the code that implements it is how a reader checks the code; a wrong citation checks nothing.
- When the rules decide a question, they decide it. An apparent choice or inconsistency in the engine is almost always
  settled by the CR: look it up before asking (`principles.owner`).

How: `cargo cr show 101.2 --brief` prints the parent rule as a breadcrumb first and then the rule asked for; read the line
that starts with your number. Annotate a rule you implement (status, why, the code), so `cargo cr` shows what the engine
does about it. Skill `cr-lookup`.

## XMage is an outside check, not the specification {#principles.xmage}

Status: **Built**: the ratchet in the commit gate (`scripts/xmage-ratchet.py`, `scripts/xmage-pass.txt`,
`scripts/xmage-known.txt`, `scripts/xmage-disputed.txt`); see `verification`.

The tests of the XMage engine, translated to our scenario dialect, are a strong independent check of cards and kernel:
someone else read the same rules and wrote the expected results. They are **not the specification**. A failing XMage
test is judged against the Comprehensive Rules and the card's rulings, and then one of these happens:

- our card or engine is wrong: fix it;
- the translation or the runner is wrong: fix the runner;
- XMage's reading is wrong: dispute it with the rule (`scripts/xmage-disputed.txt`);
- we have a bug not yet fixed: list it with its reason (`scripts/xmage-known.txt`).

The engine is never bent to pass a test, and no check is special-cased for one (`principles.classes`). The ratchet only
forbids going backwards: no test in `scripts/xmage-pass.txt` may stop passing.

Why: two independent readings agreeing is strong evidence and a disagreement is a place to look. But an engine tuned to
a test suite inherits that suite's mistakes and hides its own. The same goes for translations of our own: two conversions of
a card agreeing is not the same as being right (`principles.calibration`).

## Calibration, not accuracy {#principles.calibration}

Status: **Built** as the measure the project uses; held by the checks it names. `docs/ROADMAP.md` ("Principles that outlive
the plans") states it.

Every card is in exactly one of three states: **correct**, **flagged** (refused or gated, with a reason), or **silently
wrong**. The engine is usable for research when the silently wrong share is small *and known*. So each silent failure
found is either fixed or turned into a refusal: a compiler error, or a kernel bail-out with a reason. Accuracy over all
cards matters less than the share nobody has flagged.

What follows from it:

- **Measure the silent share by sampling.** Phase 2 of the plan converts in batches; a random sample (about 15%) is
  converted again blind and compared through the normal form (`language.normal.*`), and the differences are judged by the
  rules. The baseline and the stop rule (more than 3 wrong per 100-card batch means pause and report) are in
  `docs/MASTER_PLAN.md`; the measures are not copied here.
- **Calibration slot.** One kernel silent error is fixed per working session as a fixed slot of the work ordering
  (`principles.ordering`): the measure does not improve unless someone looks for what it misses.
- **Verify constructs, not cards.** A construct with a test protects every card that uses it; a harness test cites its
  rules (`/// CR:`) whatever XMage covers. Scenarios cover cards from outside (`cards.scenarios`).
- **Record a fact only when a card reads it.** Unread facts split states that are equivalent for play and cost hashes.
- **The hard part of rules text is reference and timing** (which object, when, for whom), not effects; and two translations
  agreeing is not the same as being right (the 2026-12-01 paper, "What formalizing Magic's card text taught us").

The record that makes this checkable is `cards/verify/` (`cards.verify`): one row per card per check, with the card's hash,
so that a row says which text it was true of.

## Design decisions are the owner's {#principles.owner}

Status: **Built** as policy.

Where a plan says "propose" (a syntax, a file format, a name, the shape of a form), an agent stops and asks; it does not
pick silently. Where the Comprehensive Rules settle a question, they settle it, and an agent looks it up first
(`principles.cr`); only a real choice goes to the owner. A decision the owner makes is recorded where it applies, with its
date and where it was made: a Designed section (README rule 4), a row of the plan, a record in `docs/reports/`.

What is the owner's: names and syntax of the language, file formats, what is quarantined (`cards.quarantine`), what the
corpus scope is (`cards.corpus`), what a gate or ratchet counts as failing, anything that moves the golden hashes on
purpose, and any change to this folder beyond correcting it to match the code.

What is not: a convention that existing forms already follow (the agent decides and reports), a bug fix with a test, and
the choice of an implementation behind a rule the CR decides.

Also standing: the owner's name, email and project details are never put into a request to an outside service; the
Scryfall importer sends a generic client name, requests the bulk files once, and never makes one request per card
(`cards.corpus`).

## How work is ordered {#principles.ordering}

Status: **Built** as policy. The plan of record is `docs/MASTER_PLAN.md`; the ordering rules that outlive plans are in
`docs/ROADMAP.md` ("How work is ordered" has the plan first, a missing piece built when cards need it, XMage, the gate). Items 3 (classify first) and 4
(the calibration slot) are the owner's ordering decision of 2026-11-23 and are **not written in `docs/ROADMAP.md` or
`docs/MASTER_PLAN.md` today** (the plan has "Step 7. Classify the gaps", done, and the stop rule, not a per-session slot).

1. **The master plan sets the order.** Currently: the final leg, converting the corpus by Commander play rank
   (`edhrec_rank`), in batches, each with a blind check and a stop rule.
2. **A missing piece is built when cards need it**, general and named after its rule, and each is a row of
   `cards/gaps.tsv`. Gaps are weighted by the cards they alone block within the current rank cutoff, cheap classes first
   (the `cost` column of the row: prelude, then ir-form, then kernel, then card-model). Why: a construct nobody is
   waiting for is vocabulary without a user (`principles.composition`).
3. **Classify before converting.** Unattempted cards are classified against the gap list so that the cards unblocked by a
   piece are known before it is built.
4. **Calibrate every session** (`principles.calibration`).
5. **The commit gate holds the line** (`verification`): nothing is committed unless `scripts/check.sh commit` itself
   exits 0, and each green commit is pushed. The number that goes into a document comes with the command that produced it,
   and a number is never copied from one document to another.
6. **XMage is a guardrail, not a goal** (`principles.xmage`).

The tiers of the gate, how to run tests and the time limits are in `verification` and `tools`; the principle behind the
limits is the one in `CLAUDE.md`: every test or diagnostic run has a time limit, a run past a minute is stuck and is
diagnosed, not waited out.

## Where defects live {#principles.defects}

Status: **Built** as guidance; the producers script is `scripts/event-producers.py`.

Lessons from the reviews, kept because they predict where the next wrong card or engine bug is.

- **Second code paths.** When a rules event has two producers (a move made by resolution and one made by an effect; a cost
  paid in casting and one paid in an ability), the second tends to lose a property of the first. Adding a second producer
  means comparing it to the first. `engine.state.follow` and `engine.events.writer` are the structural answer: one writer,
  one way to follow an object that moved.
- **Information the state does not record.** The dangerous cards ask about a fact nobody stored: who did it, from where,
  paid how, how many times this turn, what it was before it moved. When a card's text asks such a question, check that an
  event or an object records the answer (`engine.state.history`, `engine.events.kinds`).
- **Global assumptions.** Properties the code takes as fixed (the number of players, one combat per turn, cards only from
  library and hand) are checked against the rules that relax them (`principles.n-players`).
- **A rule of the language is a rule of the engine in one more place.** The compiler refuses what it cannot guarantee and the
  gate refuses what the kernel cannot run; both exist because a rule that is only a convention in the card files is
  broken by the first batch that does not read it (the lessons list in skill `card-conversion`, section 14, is the record
  of conventions that were paid for by wrong cards).

## Writing documents {#principles.documents}

Status: **Built** as policy; the folder's own rules are in `docs/architecture/README.md`.

- Every claim in a design document can be checked against the code it names; where they disagree the code wins and the
  document is corrected.
- A plan, an opinion or a report is dated and becomes a record once acted on: it moves to `docs/archive/` and what still
  holds is carried into the plan, the roadmap or this folder. Session reports stay in `docs/reports/` as dated records.
- The plan is in one place (`docs/MASTER_PLAN.md`); the project's state is in one place (`docs/ROADMAP.md`). There is no
  third.
- A form of the card language is documented where it is compiled (`//:` lines above its arm in
  `crates/tcg-lang/src/compile/`); the generated reference (`docs/language-reference.md`) is regenerated, never edited.
