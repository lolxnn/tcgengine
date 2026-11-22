Verdict: the bet is reasonable and the three additions in §5.4 are right, but I would not start K9 yet. Two premises are weaker than stated, and the process has no scalable check for well-typed wrong cards. I haven’t seen v0.5.md, so my points about kernel invariants are questions to test, not findings.

Two premises I don’t accept
“Declining engine change” is not shown. MBS and NPH are the same block as SOM, so their drop to 400 kernel lines per 100 cards is mostly mechanic reuse. The only independent comparison is SOM to ISD, 680 to 650, which is flat. Language-level novelty does fall (first-pass 77% to 84%, gaps 51, 39, 20), but kernel churn per card has not yet fallen across unrelated sets.
Token cost does not decide the strategy (§5.2.6). One full pass is about 145M tokens. Triage can only save the failed attempts, about 50M tokens at a 35% blocked rate, and those attempts produce the gap labels the plan needs. The binding costs are kernel work per construct and review of false-playables.
Q1. Missing facts?

Partly. By your own pilot, only 2 of the 7 new gaps are missing facts (who put the counters, which permission was used). The other five are turn structure, copy exceptions, a new card type, a duration and a cost rule. Missing facts are also the cheaper class, because they are additive. I’d split surprises three ways:

Facts. History facts (“this turn”, “the first time each turn”) are folds over events and can be solved once with a declared, bounded accumulator in the prelude, as XMage does with its Watchers. Provenance facts (mana source, who put counters, costs paid, cast from where) must be stamped on the carrier at creation, so the audit target is event payloads.
Broken invariants. These are the expensive ones:
“One object is one card with one face”: split, adventure, MDFC, meld, mutate, face-down, prototype, Rooms.
“Two players”: the corpus is Commander-legal, which brings several defending players, a player leaving the game (800.4) and the command zone.
“A player decides for themselves”: controlling another player, and hidden information, which one person playing both sides will never exercise.
“Turn structure is fixed”: extra combats, ending the turn, phasing.
“Casting is atomic”: backing up an illegal cast after an irreversible mana ability.
Effects on the rules objects themselves. Text-changing effects (layer 3) need IR literals to be substitutable. “Has all activated abilities of…” needs abilities as values with self-references rebound. Enters-as-a-copy needs look-ahead (614.12).

Given your research use, record a fact only when a card in the game reads it. Otherwise unobserved facts split states that are equivalent for play.

Q2. Two objectives, and choosing spikes

The shape is right, but run the spikes before bulk conversion, not alongside it. Choose them by invariant, not by card class: write down what the kernel assumes, then find one card that breaks each assumption. Each spike ends in a failing test and a diff estimate, time-capped.

Rank spikes by blast radius. Kernel-only changes cost the same at any card count. Changes to the language surface, or to a construct’s meaning, scale with cards already converted. So each .card should record the Oracle text hash and the construct versions it was converted against, so that a split construct flags its users for re-review.

Q3. The probe

The sample is adequate for the playable share (about ±5 points overall, ±7 for the 2020s stratum) and poor for gap discovery:

Cards sharing the gap	Seen at least once	Seen at least twice
300	98%	90%
100	72%	37%
30	32%	6%
10	12%	under 1%
Masking. Agents must list every gap on a blocked card, converting the rest as if the first were filled. Otherwise unlock counts are inflated: 6 of the pilot’s 19 non-certain cards were blocked on prose alone, so a real share of the 376 “cycling-only” cards will stay blocked after cycling lands.
Allocation. For certain-gap cards, measure only residual gaps; their headline outcome is already known.
Estimators. Chao2 is a lower bound and is not the planning quantity. Track the discovery curve instead: new kernel-touching gaps per 100 cards, per stratum, per wave. Greedy set cover is reliable for roughly the top 20 to 30 gaps and is noise below that. Cost the kernel mechanism, not the gap, since one mechanism often closes several.
False-playables. Sampling reviews won’t scale to 30,000 cards. Write a deterministic renderer from IR back to Oracle-template English, one template per construct, and diff it against the Oracle text. It would have caught the four “player or planeswalker” cards mechanically. Random-play fuzzing over the whole pool is a cheap complement.
Q4. Semantic model versus converting

Invest almost nothing in predicting coverage. Re-attempts need no model: if blocked cards list all their gap ids, a card is retried when all of them close. Skip the English parser and the CR embedding.

Two things are worth building. One is the renderer above. The other is mining Forge’s card scripts and XMage’s per-card classes as structured fields: effect types, trigger modes and watcher classes. That is a vocabulary for all of Magic, found empirically by the same process you are running. It fits your one finding that worked (structured fields predict), and XMage’s watcher list is most of your information audit. Use them as analysis input and backtest them like any other predictor; this doesn’t mean adopting their architecture.

Q5. Is the CR a good enough key?

No. One rule such as 608.2 covers hundreds of capabilities, most one-shot effects are plain English that the CR never enumerates, and facts have no rule number at all. An agent can always find a nearest rule, so “each gap came with a precise CR rule” is weak evidence. Key on construct and gap ids, with CR numbers as many-to-many attributes for tests and traceability. Add two inventories beside the constructs: event payloads and facts, and kernel invariants.

Q6. Intrinsic or prelude

Test: a keyword is intrinsic only if a rule outside its own 702 entry names it. You can run this as a grep over cr.txt. First strike (510.4), deathtouch (704.5h), lifelink and infect (120.3) and haste (302.6) pass. Flying and defender are ordinary restrictions and fail.

The boundary should then be drawn by hook, not by keyword. The kernel owns a closed set of extension points (block restriction, damage result, damage assignment, damage-step partition, targeting legality), and keywords are prelude names that contribute to them. The check is whether a card could grant the behaviour in prose without the keyword; if so, it has to be a hook. The hook count should plateau while keywords keep growing, and a new intrinsic with no CR procedure naming it is drift.

Q7. What would make me stop before K9
A spike shows the object model can’t express “one permanent, several cards” and “one card, several faces” without changing existing .card files.
The kernel is two-player in its types and the scope is Commander. Either build N players now or declare two-player the scope explicitly.
Text-changing effects or abilities-as-values can’t be expressed on the IR.
The renderer or a review finds more than 2 to 3% false-playables in the existing 1,046.
Double-run agreement is low: kappa under about 0.6 on blocked versus playable, or gap ids agreeing under about 70%.
On a 2020s-heavy wave, kernel lines per 100 cards return to SOM levels, or the discovery curve fails to fall over two waves.

Not a redesign, but fix it first: recording a new fact touched 19 files in a730fad. Make state encoding and hashing derived before the next few dozen facts arrive.