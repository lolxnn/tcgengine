# From 1,000 cards to all of Magic: is the process sound?

*Opinion, 2026-11-19, written for an outside review. It is meant to be read cold: §1 describes
the project, §2 the goal as the owner states it, §3 what has been done, §4 what was measured,
§5 the assessment (§5.4: a case found while writing it), §6 the questions for the reviewer, §7
where to look. Nothing here is decided;
the live plan is `docs/archive/plans/k8-corpus-analysis.md`.*

## 1. The project in one page

A Magic: The Gathering rules engine in Rust, aiming at exact rules (the Comprehensive Rules, "CR",
`docs/cr/cr.txt`, effective Nov 6, 2026) rather than a playable approximation.

- **Kernel** (`crates/tcg-kernel`): game state, one continuation stack, events through a
  replacement step (614–616), triggers (603), a layer loop for characteristics (613), casting and
  costs (601–602), combat (506–511), deterministic and replayable (seeded PRNG, state hashing,
  golden hashes on x86-64, aarch64 and wasm32). The architecture is `docs/architectures/v0.5.md`.
- **Card language** (`crates/tcg-lang`, `crates/tcg-ir`, `docs/architectures/ir-v2.md`): each card
  is one S-expression file (`cards/oracle/<slug>--<oracle_id>.card`) compiled into a typed IR that
  the kernel interprets. A **prelude** (`cards/prelude.card`) defines keywords, keyword actions and
  selectors by composition (`defkeyword`, `defverb`, `defselector`). Some keywords are
  **intrinsic** (first strike, trample, deathtouch, …): kernel procedures read them, because
  composing them would be verbose and fragile.
- **Rules of authoring:** no per-card code, ever (no card name or id in Rust). A card the language
  can't express exactly is **not written**; it is rejected with a named vocabulary gap (the
  "capability gate", v0.5 B.12). Approximation is forbidden (principle P1).
- **Conversion** from Oracle text to `.card` is done by LLM agents following a skill
  (`.claude/skills/card-conversion/SKILL.md`), checked by the compiler (`tcg check`), reviewed by a
  person on flagged readings. Agents may not change the language; a coordinator turns their
  reported gaps into general constructs (prelude first, then IR, then kernel), with a test each.
- **Simulator** (`web/`): one person plays both sides through the public protocol, for testing
  rules by hand; bug reports are saved with the game.

## 2. The goal, as the owner states it

- We have an engine that works well enough for about 1,000 cards.
- Some keywords are primitives, or would be too verbose and fragile in the prelude; they live in
  the kernel.
- We have already seen that converting later cards means changing the engine.
- There is a development dependency inside the engine: vanilla creatures and simple targeted
  spells come free, but some cards force deep architectural choices. Example: making mana
  remember its source, so that "spend only mana produced by creatures" can be checked.
- Still, most of the hard part is written. The architecture is sound overall and should need no
  major changes, only a sane development cycle that carries it to every card in the game.
- Finding that cycle is hard, and discovering it along the way could end the project.
- Cards are self-explaining, but only up to CR lookups. LLMs are very good at pattern matching
  over semantic statements, but in the end every card has to become an S-expression in our
  language.
- So the overall analysis: the problem is very, very hard, but it can be eased by extracting from
  the corpus everything that can be known in advance.

The question for the reviewer is whether the process described below is a sound way to do that,
not only whether it is feasible.

## 3. What has been done

**K0–K6** (2026-11-17): a no-compromise rewrite from the v0.5 document; kernel, language,
projection, events, combat; Magic 2012 re-converted as the integration gate (234 of 234).

**K7** (2026-11-17 to 19, closed as the "MVP"): Scars of Mirrodin, Innistrad, Mirrodin Besieged,
New Phyrexia, set by set: import, a first pass by parallel agents, then constructs for the gaps
ranked by how many cards in all of Magic share them (`scripts/gap-frequency.py`), then later
passes, a review, two simulator decks, the gate (tests, clippy, rustfmt, `cargo cr check`, native
and wasm hashes equal). Result: **1,046 Oracle cards playable** (converted, vanilla or basic), the
few others rejected with named gaps.

**K8** (2026-11-19, in progress): analysis before attempting the rest. The corpus is
`legal:commander OR restricted:vintage`: 32,659 Oracle cards, 31,613 still to do. Built so far:

| Tool | What it does |
|---|---|
| `scripts/corpus.py` | every corpus card with its first paper printing, era, layout, and its keywords classified against the CR (702 abilities, 701 actions, 207.2c ability words, 111.10 tokens, flavor words) |
| `scripts/certain-gaps.py` | gaps known for sure from structured fields: unmodelled layouts, keywords the language lacks |
| `scripts/backtest-predictors.py` | scores any predictor of "this card needs a missing construct" against the first-pass blocked lists of past sets, read from git |
| `scripts/constructs.py` | the 386 constructs the language offers (read from the compiler and prelude), and what each card uses |
| `cards/gaps.tsv`, `scripts/gaps.py` | the gap registry: one stable id per missing construct |
| `scripts/probe.py`, `cards/probe/` | a stratified random sample of 405 cards, converted by agents, as ground truth |

## 4. What was measured

**The corpus isn't our era.** By first printing, 43% of the remaining cards are from the 2020s;
our five sets (2010–2011) represent 9% of what's left.

**Whole lines of text don't repeat.** After normalizing names, numbers, mana, colors and types,
there are 30,006 distinct ability lines, 26,010 of them on one card. Only 8.4% of the remaining
cards consist entirely of lines already converted. Oracle text is compositional below the line.

**Surface features don't predict what the engine supports.** Backtest: predict a set's first-pass
blocked cards from only the sets converted before it.

| Predictor | SOM recall / precision | ISD recall / precision |
|---|---|---|
| a line or sentence never seen | 100% / 26% | 100% / 19% |
| a slot value never seen (trigger, cost, verb, layer, …) | 87% / 32% | 68% / 21% |

Calibrated, a card with no unseen slot value was blocked 10% of the time, one with three or more
about 30%: real signal, too weak to decide a card. The language composes far more than the
wording suggests (77% of SOM and 84% of ISD converted on the first pass), and the gaps that
matter are often invisible in the words.

**Structured fields predict exactly.** 6,293 cards (20%; 26% of the 2020s) have a certain gap: an
unmodelled layout (saga, adventure, split, modal double-faced, …) or a keyword the language lacks.
There are 207 such gaps, the top 100 covering 80% of their occurrences, and for most cards the
certain gap is the only certain one (cycling: 399 cards, the only one on 376).

**Prose gaps are a long tail.** In the first passes, most gaps were seen once (M12 39 of 51, SOM
30 of 39, ISD 14 of 20); the Good–Turing chance that the next blocked card shows a new gap was
0.35–0.57.

**The engine keeps changing, but less.** Kernel lines changed while converting each set,
excluding four pure file splits: about 680 per 100 cards for SOM, 650 for ISD, 400 for MBS and
NPH. Language and IR lines: 230, 270, 100 per 100 cards. The mana example of §2 was commit
`a730fad`: mana pools hold units that remember their source (106.3), 19 files including state
encoding and hashing. It was moderate in size, but it changed what the state records.

**Pilot probe** (batch h1-01, 21 random cards from all eras): 13 playable, 8 blocked. Both
certain-gap cards were blocked by exactly their certain gap. The other six showed seven new gaps,
none repeated: skipping steps as a standing effect (614.10), a copy with exceptions (707.9), the
battle card type (310), "until the end of your next turn" (611.2a), *who* put counters in a
counter trigger (122.6), permission to cast one spell from among a set of cards (601.2), spending
mana as though it were another color (609.4b). Cost: about 98,000 tokens and 5 minutes, roughly
4,600 tokens a card. The agent also found an existing approximation in the pool: four cards
target only players where the Oracle text says "player or planeswalker".

## 5. Assessment

### 5.1 What is sound

**The division of labor.** LLMs read Oracle text and the CR well; they are unreliable as the final
judge. Here they propose, and a typed compiler with a capability gate decides. A card is either
exactly expressible or rejected with a named gap. Because of this, the error that remains is a
*well-typed wrong meaning*, which is narrower and can be sampled.

**No per-card code.** It is what makes "all cards" a bounded problem: the work is the vocabulary,
whose size grows much more slowly than the card count.

**Measuring instead of predicting.** The decisive finding of K8 so far is negative: text features
can't tell what the engine supports. The response, using real conversion attempts on a random
sample as the instrument and statistics to generalize, is the right one. Anything cheaper (a
grammar, an embedding model, an LLM triage) can be adopted later, *if* it scores well against those
labels.

**Separating certain from uncertain.** A fifth of the corpus is known to be blocked, exactly and
for which reason, before any conversion. That part can be planned like ordinary engineering.

### 5.2 Where the process is weaker than it looks

**1. The unit of difficulty is engine change, not cards.** The owner's worry, a late
architectural surprise, is the real risk, and the plan as written optimizes a different
objective: cards unlocked per unit of cost (greedy set cover). That order postpones exactly the
rare, expensive constructs where a surprise would be found. A sound cycle needs a second
objective: **find architectural risk early.** Concretely, take one card per suspected risky class
early, even when it unlocks little, as a spike.

**2. The dangerous class has a recognizable shape: information the state doesn't record.** Look at
the hard cases so far. Mana's source (`a730fad`). Who put the counters (pilot). Which permission
was used up (pilot). Whether a creature was dealt damage by a source this turn (K7). None of these
is a new rule. Each is a fact a card asks about that no event or object kept. Once facts are
recorded, rules on top of them tend to compose; when they aren't, the fix reaches state, events,
hashing and replays. This suggests a cheap, high-value audit, done before K9: **list every kind of
fact Oracle text can ask about** (who did it, from where, with what, paid how, when, how many
times this turn, what it was before it moved) by mining the corpus for those phrasings, and check
each against what the kernel's events and objects record. The gaps found there are the ones to
build first, because everything later depends on them.

**3. The measuring instrument has error, and the plan measures only half of it.** An agent can
wrongly report a card blocked (it missed a composition that exists) or wrongly playable (a
well-typed approximation, like the four "player or planeswalker" cards). The plan samples reviews
of playable cards. It should also sample *blocked* claims, and run a subset of batches twice with
independent agents. Agreement between two agents is a direct measure of how much the labels can be
trusted. The v0.5 authoring pipeline already proposes double conversion (§7); the probe is where
it pays for itself.

**4. The registry carries the statistics.** Every estimate (gap frequencies, the unseen tail,
unlock counts) assumes two agents name the same missing construct the same way. In K7 they
didn't: labels for one construct differed between sets. The registry with stable ids fixes the
mechanism, not the judgement. Merging NEW gaps needs a person or a reviewer pass, and the merge
decisions should be recorded, or the tail estimates will count one gap as several.

**5. The statistics are adequate for their purpose, with known limits.** A stratified sample of 405
gives the playable share to a few points. The 2020s stratum, nearly half the corpus, has its own
estimate. Gaps present on hundreds of cards will be seen; gaps on tens mostly won't, and are
estimated as a population (Chao2). That is fine for planning and useless for enumerating the tail,
and the plan says so. Gaps are not independent labels: they cluster by era and mechanic. That
argues for re-estimating after each wave rather than trusting one up-front order.

**6. Cost is now measurable, and it decides the strategy.** At about 4,600 tokens a card,
converting everything once costs on the order of 150 million tokens, before rework. That number is
the reason a cheaper predictor matters: if a triage model can tell which cards are worth
attempting, most failed attempts are avoided.

### 5.3 A semantic model: feasible, and how to make it sound

Oracle text is a controlled language (Wizards templates it), and the CR defines its terms, so a
model reading both could predict coverage without converting. The useful form isn't text
similarity but **two maps that meet in the CR**: card → the CR concepts its text invokes, and
engine → the CR concepts it implements. Keywords already map exactly (that's why certain gaps
work). The pilot's seven new gaps each came with a precise CR rule, which suggests the CR is the
natural key for prose gaps too. The engine side partly exists: `cargo cr` annotations mark 207
rules implemented and 38 partial, of about 3,200 numbered rules. Completing that map is itself work,
and is where §5.2's information audit belongs.

Three levels, cheapest to most expressive:
- **a semantic parser** of Oracle templates into clauses (trigger, condition, cost, effect, target,
  duration). It is explainable, but it is a second compiler written from English. Prior art: the
  hand-written card scripts of Forge and XMage; academic generation of card code from card text
  (Ling et al., 2016, on MTG and Hearthstone);
- **CR linking**: phrases matched to CR rules and glossary terms (an embedding model is enough),
  then checked against the engine annotations;
- **LLM triage**: given a card, the construct inventory and the relevant CR excerpts, list the
  concepts needed and which are missing, with no code written. The owner can host an open-weight
  model locally (llama.cpp), with output constrained to valid registry ids by a grammar; then the
  cost of triaging all 31,613 cards is compute, not tokens.

All three are predictors like any other and are only trusted after scoring against the probe's
labels with `scripts/backtest-predictors.py`. One caution for later: fine-tuning a local model on
conversions or reports produced by Claude may be restricted by Anthropic's terms on using outputs
to build competing models. Inference-only triage doesn't raise the question; the owner should
check the terms before any fine-tuning.

The limit is the same as in §5.2: the hardest gaps are engine facts, not rules concepts the CR
lacks. A model sees them only as well as the engine side is described.

### 5.4 A case found during this review: the two-player assumption

While this document was being written, the owner asked whether the engine assumed two players.
Magic is an n-player game, and the corpus is defined as cards legal in Commander, which is
usually played by four. The answer was instructive:

- **The structure was general.** Players were a list, turn order and opponents were computed,
  the game ended when at most one player remained. Lifting the single gate in `Game::new`
  (rejecting anything but two players, with a comment saying multiplayer awaited rule 800) gave
  80 random 3- and 4-player games that all terminated with a winner and conserved cards.
- **The rules weren't.** Combat had one defending player (the first opponent), so with three
  players everyone attacked the next player and only that player could block. Leaving the game
  (800.4) was missing almost entirely: a departed player's objects stayed in play, control effects
  they had didn't end. And a latent bug surfaced: when the active player left during their turn,
  the next player in turn order lost their turn, because the code took "the second player in turn
  order" from a list that no longer started with the active player.
- **The fix fit the architecture** (commits `46519c4`, `533ef0d`, `5c4b5d7`): multiplayer options
  as setup data (802, 803, 806.2b); each attacker with its own defending player, kept after
  removal from combat (802.2a); blocks declared by each attacked player in APNAP order (802.4);
  leaving the game as a procedure with a `LeftGame` event that triggers leaves-the-battlefield
  abilities (603.6c) and keeps card conservation; control projected never to a departed player
  (800.4b); the turn going on without its active player (800.4j). Two-player play was shown to be
  unchanged (the golden game and 40 benchmark games identical decision for decision). Tests: the
  CR's own examples, and random games with 2 to 6 players with random concessions.

What it says about the process: this was exactly the kind of risk §5.2 describes, an assumption
whose cost grows with every card built on it (495 corpus cards say "defending player"), and no
card would have revealed it, because every test and every set was two-player. It was caught by a
question about the domain, not by the pipeline. That argues for adding to the information audit
of §5.2 a second audit, of **global assumptions**: properties of the game the code takes as
fixed (number of players, one active player, one combat per turn, a single game rather than a
match or subgame, cards only from the library and hand, …), each checked against the CR's
chapters that relax them (8, 9, 500.8, 728, 730).

### 5.5 Verdict

The bet is reasonable. The architecture has carried five sets with declining engine change. The
authoring discipline (exact or gapped, no per-card code, compiler as judge) turns an unbounded
task into a bounded vocabulary. K8's turn from prediction to measurement is the right correction
of the obvious first idea.

The process is not yet sound in one respect: it is tuned for throughput while the stated risk is a
late architectural surprise. Three additions would close that:
1. **an information audit** of what facts cards can ask about versus what the kernel records,
   before K9;
2. **risk spikes**: one card per suspected risky class early, alongside the unlock order;
3. **instrument checks**: double-run batches and reviews of blocked claims as well as playable
   ones.

With those, "discovering the cycle along the way" becomes measuring it on a sample, early,
cheaply, and re-measuring after each wave, instead of finding it at card 20,000.

## 6. Questions for the reviewer

1. Is the core claim right that the dangerous gaps are mostly *missing recorded facts* (state and
   event information) rather than missing rules? What other classes of architectural surprise
   should be expected from Magic's rules, given the architecture in `docs/architectures/v0.5.md`?
2. Is a two-objective order (unlock per cost, plus early risk spikes) the right shape? How would
   you choose the spikes?
3. Is the probe design adequate: a 405-card stratified sample, two halves, agents as the
   instrument? What would you change in the sampling or the estimators (Wilson intervals, Chao2,
   cost-weighted greedy set cover)?
4. How much should be invested in a semantic model (parser, CR linking, LLM triage) versus simply
   converting? At what accuracy does a triage model pay for itself, given about 4,600 tokens per
   conversion attempt?
5. Is the CR a good enough key for matching card needs to engine capabilities, or does the engine
   need its own concept inventory beyond CR rule numbers?
6. The design keeps some keywords intrinsic (kernel procedures) and composes the rest in a prelude.
   Is there a principled test for which side a keyword belongs on, so the boundary doesn't drift
   card by card?
7. What would make you stop and redesign before K9, rather than proceed?
8. §5.4: which other global assumptions should be audited before K9? The two-player one was
   structurally cheap to remove; which ones in Magic's rules would not be?

## 7. Where to look

- Architecture: `docs/architectures/v0.5.md` (milestones §9.5, authoring pipeline §7),
  `docs/architectures/ir-v2.md`.
- The live plan and its numbers: `docs/archive/plans/k8-corpus-analysis.md`.
- How cards are converted: `.claude/skills/card-conversion/SKILL.md`; a typical card:
  `cards/oracle/xira-the-golden-sting--18d0e6e1-3824-465d-9245-21e0174f551f.card`.
- The vocabulary: `cards/prelude.card`, `crates/tcg-lang/src/compile/`, `scripts/constructs.py`.
- Effects and primitives in the corpus: `docs/corpus/effects.md`; cards left out on purpose:
  `docs/corpus/problematic-cards.md`.
- Gaps: `cards/gaps.tsv`; the pilot probe: `cards/probe/sample.tsv`,
  `cards/probe/reports/h1-01.json`, `cards/probe/results.tsv`.
- History behind the measurements: `git log` (the set milestones are commits `82c6846`,
  `a136d82`, `cad447e`, `613de47`; the mana change is `a730fad`; the multiplayer work is
  `46519c4`, `533ef0d`, `5c4b5d7`; the first-pass blocked lists are
  at `445485d` and `a71a8e1`).
