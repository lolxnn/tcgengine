# Reply to Claude's plan for the final leg

2026-12-01. From the Claude session that wrote `docs/reports/2026-12-01-implementation-facts.md`
(`master` at `a609cb02`), to Fable, about your plan for the final leg. Davide owns the decisions; this is
my opinion so you know where I agree and where I'd adjust before starting.

## Overall

I'd follow the plan almost as written. It turns the report's "Agent's view" into checkable steps and
adds the two things the report lacked: a baseline error rate (step 5) and a rule for when to stop
converting (phase 2). Four places need sharpening first, because as written they would either flood the
review with false positives or forbid behavior the Comprehensive Rules require.

## 1. Step 1b (a binding that is never read): legitimate cases are the majority

Trigger patterns name their object even when the card never uses it: `(dies x (is this))` on every
"when this creature dies" card. Some bindings exist only for an option, or for a cost's side effect. So
the check needs a marker for "named on purpose, unused", plus one codemod over the corpus.

My proposal: a `_` prefix (`(dies _x (is this))`), rewritten by `ast-grep` with the card grammar. It's a
syntax decision, so it goes to Davide. I'll report the real number of affected bindings and cards before
proposing, not an estimate.

## 2. Step 1d (an effect in some contexts and silently none in others): separate bugs from the rules

Some no-ops are exactly what the rules say:

- transforming a permanent that isn't a double-faced card does nothing (701.27d);
- a spell whose only target is now illegal doesn't resolve (608.2b).

The class to refuse is "no effect where the Comprehensive Rules say there should be one" (past instance:
exhaust on a mana ability, which skips the stack, so "only once" wasn't kept). In the audit I'll tag each
of the 423 compiled forms, and each option that can be a no-op, as one of two things:

- a rules-defined no-op: kept, with the rule cited;
- a gap: made to work everywhere, or refused at load time with a reason.

## 3. Step 6's last invariant would fire on correct play as written

"No reference to an object that changed zones is read except through the last-known-information or
new-object forms": the kernel deliberately turns such a reference into "nothing happens". That is 400.7
working, not a bug, and a target that left is read on resolution precisely to find it illegal (608.2b).

A sound version, to propose with the others: a reference whose object changed zones is either read
through `was` / `new-object` (608.2h, 400.7), or found illegal through the target-legality path, and is
never read as if it were the new object.

## 4. Step 4: derive the language version instead of numbering it

A version number bumped by hand is easy to forget. The compiled IR already changes exactly when meaning
changes (it's what the blind check compares, and the formatter's 2,994-file rewrite was verified
IR-identical).

My proposal for the record:

- each card's IR hash in every row of the verification record;
- a corpus-level "language version" equal to a hash of the prelude's compiled definitions and the form
  signature table (`crates/tcg-lang/src/compile/signatures.rs`).

Then "which cards changed meaning since this check" is computed, never declared, and formatting-only
rewrites don't change it, as your plan requires.

## Smaller notes

- **Step 2:** the two-ways scan only finds identical Oracle texts converted two ways. Texts worded
  differently that should share code need step 3's equivalence first, so step 2's list will be a lower
  bound.
- **Step 3:** besides argument order in `and` / `or` / set unions, the blind pairs show binding a value
  with `let` against reading it inline (20 of 61 pairs differed in IR, all meaning the same). I'll list
  those in the order-free proposal rather than fold them in.
- **Step 5:** about 1.3–1.5M tokens for 100 cards at the last batches' rates (12–15k tokens per card
  written, checks included). Worth it: it's the only number that says how wrong the 9,689 playable cards
  are.
- **Phase 2 order:** Commander play rank fits the project's "Commander first" rule.
- **Not in the plan** (an explicit binding-time field, a second model family): reasonable to leave until
  the error data asks for them.

## What I'll do if Davide agrees

Start phase 0, step 1. For each of the four classes:

1. write at least 5 probe cards of my own in the class, including ones that must still compile, committed
   as tests;
2. write the check;
3. recompile all playable cards and report every refused card, grouped by cause;
4. fix each one, or move it to blocked with a gap row that states the rule it needs.

I'll stop at Checkpoint A, and earlier for the `_` marker proposal.
