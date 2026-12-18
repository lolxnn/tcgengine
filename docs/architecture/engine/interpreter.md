# The interpreter {#engine.interpreter}

Status: **Built**, `crates/tcg-kernel/src/interp/` and `crates/tcg-kernel/src/value.rs`. Written from the code, 2026-12-14.

The interpreter runs the IR of a card's abilities directly. It has no card knowledge: it reads `Program`, `Stmt`,
`Verb`, `Expr` and `Pred` (described in `language.*`) and turns them into questions to players and events proposed to
the event machinery (`engine.events.*`). Everything a program does to the game is an event; nothing mutates state
from here. `interp/` reads state through `Game` and writes only by returning `Next` values to the frame loop
(`engine.turn.*`).

| Part | Files | Id |
|---|---|---|
| Program frame, work stack, waits | `interp/mod.rs`, `interp/exec.rs` | `engine.interp.frame` |
| Values | `value.rs` | `engine.interp.values` |
| Statements and questions | `interp/exec.rs` | `engine.interp.statements` |
| Captures | `interp/exec.rs` (`capture`), `interp/mod.rs` (`Acted`) | `engine.interp.capture` |
| Verbs | `interp/verbs/` | `engine.interp.verbs` |
| Expressions | `interp/expressions/` | `engine.interp.expressions` |
| Predicates and history patterns | `interp/predicates.rs` | `engine.interp.predicates` |
| Targets | `interp/mod.rs` (`target_candidates`) | `engine.interp.targets` |
| Departed objects: LKI vs projection | across the above | `engine.interp.lki` |
| Traps | | `engine.interp.traps` |

## What a program is run with {#engine.interp.context}

Status: **Built**, `interp/mod.rs` (`Ctx`, `ProgKey`, `Prog`, `ProgFrame`).

| Item | Meaning |
|---|---|
| `Ctx.this` | the spell, or the source of an ability (an ability's source may have left play) |
| `Ctx.you` | the controller of the program (113.8: who activated it, or controlled the source when it triggered) |
| `Ctx.it` | inside an `affect` rule or a predicate comparison: the object being looked at |
| `ProgKey` | `(card, ability index)`; the program is found in the card database, never copied into the frame |
| `Prog::Rule(Arc<Program>)` | a program owned by a rule rather than a card ability: a replacement's `instead` body, a delayed trigger's program, a reflexive trigger's, an "as it enters" body |
| `env: Vec<Value>` | the bindings, one slot per `Bind` the compiler numbered in the program (`prog.binds`) |

`Ctx` is `Copy` and cheap; it is passed with `env` into every `eval` and `matches`. An expression never sees the
frame, only `(ctx, env)`.

## The program frame and its continuation {#engine.interp.frame}

Status: **Built**, `interp/mod.rs`, `interp/exec.rs` (`step_program`).

A program is not run by the Rust call stack. It is a `ProgFrame` on the kernel's frame stack
(`engine.turn.frames`) with an explicit continuation, so that it can stop at any statement for a player's decision
and be saved, replayed and cloned.

**Why explicit.** The engine is a state machine driven by `Response`s (`engine.api.*`). A program that asks "choose a
creature" must give control back to the caller and resume exactly there later. Recursion would not survive that, nor
undo, replay or branching for the bots and the web client.

The continuation is `work: Vec<Work>`, a stack. The top item is what runs next:

| `Work` | Meaning |
|---|---|
| `Block { path, next }` | a block of statements and the index of the next one; `path` is the position of the block as `(statement index, child block)` pairs from the body down, so the block is looked up again in the program each step rather than cloned |
| `ForEach { at, items, next, acc }` | a loop in progress: the items were evaluated once when the loop began (608.2h: determined once), `next` indexes them; `acc` is the `as` slot that `yield` accumulates into |
| `EndTogether { capture, from }` | the end of a `together` block: propose what was collected as one batch |
| `Run { frames }` | child programs run one after another (702.85b: the actions a cascading player takes) |

`step_program` loops: pop finished work, run the next statement with `exec`, and return when a statement returns
`Some(Next)`. The `Next` values it returns:

| `Next` | When |
|---|---|
| `Pop` | the work stack is empty: the program is done |
| `Ask(frame, player, DecisionKind)` | a decision; the frame carries its `Wait` |
| `Call(frame, child)` | a child frame must run first: a `Propose` frame for events, a `Pay` frame for a cost, a cast, or a `Run` child |
| `Keep(frame)` | after a response was folded into the frame, keep running it |

**`if` and blocks** push a `Block` with the child index (`Stmt::If` picks `then` or `otherwise`). **`as`** wraps a
statement: `Stmt::As` calls `exec` on the inner statement with the capture slot. `unwrap_as` and `child` in
`mod.rs` are how paths see through `as`.

### Waiting and resuming {#engine.interp.wait}

Status: **Built**, `interp/mod.rs` (`Wait`), `interp/exec.rs` (`handle_program`, `ask_wait`).

`f.wait` says what the frame is waiting for. When a response arrives, `handle_program` matches `(wait, response)` and
folds the answer into `env` or into the work stack, then returns `Next::Keep`. Any other pairing is
`unreachable!`: the protocol layer has already validated the response (`engine.api.*`).

| `Wait` | Asked by | Answer becomes |
|---|---|---|
| `Child { bind, kind, log_from, of }` | any statement that proposed events or paid | the capture (see `engine.interp.capture`) bound to `bind` when the child returns |
| `Choose` | `choose` | objects one at a time (`Response::Object`) until `remaining` is spent or `Done` (when `can_stop`) |
| `May`, `PayAsk` | `may`, optional `pay` | a yes/no; yes pushes the body block, no binds `false` |
| `Player`, `Number`, `Value` | `choose-player`, `choose-number`, `choose-value` | a bound player or integer; a card name is stored as its card id |
| `Color` | adding mana of one chosen color | an `AddMana` event |
| `NewTarget`, `Retarget` | `choose-new-targets`, `retarget` (115.7) | `BecameTarget` + `Bound` events |
| `PlayFace` | playing a card as a land or free spell (712.9, 601.3e) | a land move or a free cast |
| `Attacking` | tokens entering attacking (508.4) | an attacked player or planeswalker |
| `Ordering` | cards onto a library (401.4) | the next card in the owner's order |

**Re-running a statement.** `Attacking` and `Ordering` ask several questions inside one statement. Each steps the
block's cursor back (`*next -= 1`) before asking, and keeps the answers so far in `f.attacked` / `f.ordered`. The
statement therefore runs again from the top with the earlier answers in hand, until it has all it needs. Any code
that adds a multi-question statement follows this pattern; the other waits answer in one step.

**One decision, one object at a time.** `choose` asks per object, not per set, so that the offered set can shrink
after each pick: `choosable` removes what is chosen and what is no longer "related" to the picks (601.2c `among`
relations, 201.2b different names); `total` (mana value or power adding up to N) trims candidates that would
overshoot, counting negative values still to come (107.1b). If the choice is forced (fewer candidates than the
count, 609.3, unless the order matters or relations apply) it is bound without asking.

## Values and bindings {#engine.interp.values}

Status: **Built**, `value.rs`.

`Value` is the one runtime type of bindings and expression results.

| Variant | Use |
|---|---|
| `None` | unbound, or an illegal target (608.2b): actions on it do nothing |
| `Int`, `Bool` | numbers (everything numeric is `i64`, arithmetic saturates, division by zero is 0), conditions |
| `Player`, `Players`, `Object`, `Objects` | who and what |
| `Targets` | a multi-target slot (objects and players, 601.2c) |
| `Shares` | a division among targets (601.2d) |
| `Mana`, `Pred`, `Cost` | a mana cost, a predicate, a cost as data: keyword arguments ("ward {N}", "affinity for ...") |
| `Votes` | the votes of one vote, in order cast (701.38a) |

Accessors are deliberately lenient: `objects()` and `players()` flatten singular, plural and `Targets` to a list;
`int()` gives 0 for anything but a number or a boolean (a boolean is 0 or 1); `truthy()` is `true` only for `Bool(true)`. A wrong-typed read is empty, not an
error. The compiler checks types (`language.*`), so the interpreter treats a mismatch as "nothing there".

`Value` implements `Canon` (the stable encoding used for state hashes, `engine.state.encoding`); every new variant needs
a tag there, and golden hashes change if an existing tag's encoding does. `Pred` and `Cost` values hash through their
derived encoding (`derive(Canon)`).

### Bindings and scope {#engine.interp.scope}

Status: **Built**, `interp/exec.rs`, `interp/expressions/values.rs`.

There is one flat scope: `env` is a vector indexed by the compiler's slot numbers. There is no push or pop of scopes;
the compiler gave every `let`, `as`, loop variable, target slot and cost-bound name its own slot. Consequences:

- `Expr::Var(b)` reads `env[b]` (a missing slot reads `None`).
- A target slot (header `targets`) is filled when the spell is cast and read through the same `Var`; resolution
  rewrites the slots it finds illegal (`engine.interp.traps`).
- `let` evaluates now and binds a **value** (numbers, sets of ids). It fixes the number, not what an object is
  (`let_fixes_numbers_not_objects`): an object bound by `let` is read later as it then is.
- `for-each` writes its variable into the same slot each iteration. Loop items come from the set evaluated once at
  loop start; players that were targeted are sorted into turn order first (101.4).
- A delayed trigger (`Stmt::Delayed`), a reflexive trigger (`Stmt::Reflexive`) and a continuous effect
  (`Stmt::Effect`) take a **copy** of `env` with them (603.7a); later changes to the frame do not reach them.
- `MaxOver`, `SumOver` and `SomePlayer` evaluate their body in a copy of `env` with the loop slot written, growing
  the copy when the slot is beyond it.

## Statements and the questions they ask {#engine.interp.statements}

Status: **Built**, `interp/exec.rs` (`exec`).

`exec` runs one statement. It first clones `env` (so each statement reads one fixed snapshot while it writes the
frame). It returns `Some(Next)` to suspend, `None` to continue.

| Statement | What it does |
|---|---|
| `Let` | evaluate and bind |
| `As` | run the inner statement, binding what it did (`engine.interp.capture`) |
| `If`, `ForEach`, `Together` | push work (blocks, a loop, an `EndTogether`) |
| `May` | ask yes/no; first applies 603.2h: a "do this once" instance that resolves after the action was already done this turn does nothing |
| `Choose`, `ChooseValue`, `ChoosePlayer`, `ChooseNumber`, `ChooseRandom*` | decisions; random choices are events too (`RandomObjects`, `RandomPlayer`), so they are logged and replay deterministically |
| `Pay` | a cost paid during resolution (118.12): `start_pay` calls a `Pay` frame inside its own journal scope; optional and unaffordable means "declined" without asking |
| `Effect` | create a continuous effect (611.2): the affected sets are fixed now (611.2c) and given to a `CreateEffect` event |
| `Delayed` | `CreateDelayed` event (603.7) |
| `Reflexive` | an `AbilityTriggered` event that goes on the stack when a player would next receive priority (603.12) |
| `CascadeActions` | runs the cascading player's "as you cascade" rules as child programs (`Work::Run`, 702.85b) |
| `Remember` | `Remember` event on `this`; objects add to what was remembered |
| `RecordVote`, `RevealVotes` | build the `Votes` value; `Voted` events (701.38a) |
| `DidOnce`, `Yield` | the once-per-turn marker (603.2h), and add to a loop's accumulator |
| `Verb` | `engine.interp.verbs` |

Statements that act on the game are always events. The only direct writes from `exec` are to `env`, to the frame, to
`Game::last_pay` / `last_bound` (side channels from `Pay`) and, in the verb helpers, `state.apply` for **preparation
events** (below).

### Effects fix their values when created {#engine.interp.effects}

Status: **Built**, `interp/exec.rs` (`effect_event`, `grant_args_now`).

A continuous effect from a resolving spell or ability is created with its numbers already computed (611.2c): `lock`
replaces `+X/+X`, set-base-P/T, hand size and "enters with" counts by constants evaluated now, unless the expression
reads `it` (per affected object), which stays live. Grant arguments (keyword parameters of a granted ability) are
evaluated now per affected object. A copy effect fixes its copiable values as it begins (707.2c). `X` is stored with
the effect (611.2d). A `While` duration that is false now, or failed while the spell was on the stack and held again
before it resolved (`while_regained`, 611.2b), creates nothing.

## What an action did: captures {#engine.interp.capture}

Status: **Built**, `interp/exec.rs` (`capture`), `interp/mod.rs` (`Capture`, `Acted`).

`(as x (verb ...))` binds `x` to **what the verb did**, so that later statements say "that card", "the damage dealt",
"if you paid". The binding cannot be read from the verb's arguments: a replacement may have changed what happened, a
card may have moved to a new object (400.7), a regenerated permanent is tapped, not destroyed.

How it works:

1. `verb_events` (the end of every verb) notes the **log position** before proposing, and an `Acted` summary of the
   events it proposed: which objects were moved, tapped, countered, whether tokens or draws were part of it.
2. The program waits in `Wait::Child { bind, kind, log_from, of }`.
3. When the child returns, `capture(kind, log_from, of, joined)` **reads the log from `log_from`**: what actually
   happened after replacement and prevention, not what was proposed.

`Capture` kinds and what each reads from the log:

| Kind | Binds | Read from |
|---|---|---|
| `Moved` | the objects the verb acted on, as **new** objects (the id after the move) | `Move{new}` of objects in `of.objects`; `PutCounters`; `CreateTokens` of this verb; `Draw`; `Tap`/`Untap` |
| `Link(src)`, `LinkedOnly(src)` | `Moved`, plus a `Link` event for objects now in exile (610.3; without automatic return, 607) | |
| `Damage`, `Life` | the sum of damage or life events | `Damage`, `LifeGain`, `LifeLoss` |
| `Paid` | `Bool` | `last_pay`; also the objects a cost's parts bound (118.12) |
| `Cast` | the spell a free cast put on the stack (608.2g, 400.7) | `Cast` |
| `Copied`, `Flip`, `Roll`, `Phase`, `RandomPlayer`, `RandomObjects` | the copy, a coin result, a die result, the first combat phase added (500.8), a random choice | the matching event |

Two details keep it honest:

- **`Acted` restricts "what moved" to this verb's own events.** Without it, `as` would bind everything that
  happened because of the verb (a death trigger's moves, a returned card). `joined` further restricts to the
  event lineage when the verb ran as a replacement program in a batch with other events (614.5).
- **`Moved` returns new object ids** (400.7j: an effect that moves an object to a public zone finds the new
  object). A move into a hidden zone is flagged in checked mode (`note_capture`): the effect is not meant to find
  it there (400.7e, f).

If a verb proposes no events, the capture is an empty set (or 0 for `Damage`/`Life`), not `None`.

### together: one batch {#engine.interp.together}

Status: **Built**, `interp/exec.rs` (`Work::EndTogether`), `interp/verbs/mod.rs` (`verb_events`).

`together` collects the events of its statements and proposes them as **one batch**: they are applied
simultaneously and replacement effects see them together (e.g. "destroy all": every destruction is in the batch).
`verb_events` checks `f.together.last_mut()`: if a buffer is open the events go there tagged with their own cause
(a discard stays a discard, a sacrifice a sacrifice); otherwise it proposes now. At `EndTogether`:

- Two parts that move the same object move it once (the first part's way).
- A nested `together` without a capture folds into its parent (several fights at once).
- **Draws are proposed after the rest** of the batch (121.2): a replacement of the draws sees the other events
  already done (a hand exiled in the same instruction is empty). The capture's log position is taken from before
  the first part so it still sees all.

## Verbs: proposed, never done {#engine.interp.verbs}

Status: **Built**, `interp/verbs/mod.rs` and its subfamily files.

A verb builds **events** and hands them to `Frame::Propose`, which runs replacement and prevention effects
(614, 615) before applying them (`engine.events.propose`). The interpreter never applies a game-changing event
directly.

**Why.** Rules 614 and 615: any event that would happen may be replaced or prevented, and the card text that does
it is data in the same IR. Funnelling every verb through proposal means each replacement works for every verb that
produces the event, with no per-card or per-verb code: a card that says "if a creature would die, exile it
instead" sees the move produced by destroy, sacrifice, state-based actions and a combat kill alike.

`Game::verb` is a dispatcher by verb variant to one function per family, each file with a `verb_kit!` macro that
gives the arms their helpers:

| Helper | Meaning |
|---|---|
| `ev(g, e)` | evaluate an expression in the frame's `ctx` and `env` |
| `live(g, e)` | the objects of an expression that exist now and are not phased out (702.26b), each once |
| `player(g, e)` | the first player of an expression |
| `mv(o, zone, place, tapped, controller)` | a `Move` event template |
| `on(g, o, zone)` | whether `o` is in that zone and not phased out |
| `aura(g, o, transformed)` | whether the card (or its back face) is an Aura |

Each family function returns `(cause, events, capture kind)` and ends by calling `verb_events`.

### The verb subfamilies {#engine.interp.families}

Status: **Built**, `interp/verbs/*.rs`. Verbs are one of the language's ten families (`language.ir.families`); they
are split into ten subfamilies. The same names are the files of `crates/tcg-lang/src/compile/verbs/` and the
subheadings of the verbs section of `docs/language-reference.md`: the IR verb, its compiler arm and its interpreter
arm are found in the same-named file of each layer.

| Subfamily | File | Verbs and what they stand for |
|---|---|---|
| zones | `zones.rs` | move, destroy, sacrifice, discard, draw, exile-linked, exile-until, shuffle, reveal, look-at, foretell, plot, warp, enters-tapped, enter-with-counters |
| mana | `mana.rs` | add-mana (restrictions 106.6, riders, durations) |
| faces | `faces.rs` | transform, turn face, put face down, phase out, tap, untap, prepare, unlock door, encode |
| counters | `counters.rs` | put, remove, move, double, add one of each kind |
| stack | `stack.rs` | counter, retarget, cast-paying, play-free |
| tokens | `tokens.rs` | create tokens (with counters), token copies, emblems, copy card, copy spell |
| damage | `damage.rs` | damage, gain and lose life, remove damage, win and lose the game |
| control | `control.rs` | attach, unattach, pair, control next turn |
| designations | `designations.rs` | designate, monarch, city's blessing, day/night, keyword actions, coin flips, die rolls |
| turn | `turn.rs` | extra turn, end turn, add phases, skip combat, remove from combat, saddle |

(Expressions have seven subfamilies in the same shape, `engine.interp.expressions`.)

### Rules every verb follows {#engine.interp.verb-rules}

Status: **Built**.

- **Illegal or absent objects are filtered, not errors.** `live` drops objects that left, and each verb filters by
  the zone it needs (`destroy` only permanents, `discard` only cards in hand, `sacrifice` only what the program's
  controller controls when the object is `this`). A verb on an empty set proposes no events and binds an empty set.
- **Phased-out permanents are not acted on** (702.26b).
- **Numbers are clamped at the verb** (`.max(0)`), and 0 damage, 0 life and 0 counters produce no event (120.8).
- **Sources are read through last known information** where they may be gone (`damage` reads deathtouch, wither
  and infect from `chars_or_lki(source)`, 608.2h).
- **Static restrictions are checked when building the events** that need them: "can't be countered", "can't win",
  "can't lose", can't be attached (`attachment_legal`), no player who has left the game as a target (800.4).
- **Cause matters.** `Cause::Destroy` vs `DestroyNoRegen`, `Sacrifice`, `Discard`, `Exile`, `Counter`: replacement
  patterns and triggers (`dies`, "if it would be discarded") read it. A replacement program that moves the
  replaced card keeps the inherited cause (`ProgFrame::propose_mixed`), so a replaced discard is still a discard.
- **Rules that apply before the event** are applied immediately through `state.apply`, never proposed, when the
  replacement of the event must see them: an object put onto the battlefield face down is turned down first
  (`turn_down_to_enter`; if the entry is forbidden it is turned back), one entering transformed is marked
  (`WillEnterTransformed`, 614.12), a craft's materials are marked (`WillBeCrafted`, 702.167a), a continuous effect
  of "enters as/with" begins before the move (`is`, 611.2e). These are the only events a verb applies directly:
  they describe the object that will enter, not a game event.
- **Entering effects** (`EnterTapped`, `EnterWithCounters`) belong to a program run as a replacement of an entry
  (614.12a): they find the entering object in `f.entering` and ask the innermost `Propose` frame for it to change.

## Expressions {#engine.interp.expressions}

Status: **Built**, `interp/expressions/`.

`Game::eval(ctx, env, e)` is `eval_in` with the **current projection** as the characteristics view. `eval_in`
dispatches on the variant to one of seven subfamilies, each a file with a `match` ending in `unreachable!` (the
dispatcher lists every variant, so a new `Expr` variant is a compile error until placed):

| Subfamily | File | Reads |
|---|---|---|
| values | `values.rs` | literals, `Var`, `X`, arithmetic, comparison, connectives, `When`, `MaxOver`/`SumOver`, `Share`, mana arithmetic |
| players | `players.rs` | `You`, opponents, players, defending players, owner/controller of, life, whose turn, `SomePlayer`, commanders |
| objects | `objects.rs` | `This`, `It`, `Objects` (zones x owner x predicate), `Count`, `Exists`, `Holds`, `Was`, `NewObject`, `Linked`, `Chosen`, library tops, `Union` |
| characteristics | `characteristics.rs` | power, toughness, mana value, counters, devotion, colors/types/names among, party size |
| history | `history.rs` | this turn / last turn / this game, attacked this combat, times resolved this turn |
| casting | `casting.rs` | mana spent, colors spent, paid with, kicked, times paid |
| votes | `votes.rs` | votes, monarch, city's blessing, day/night, designation values |

`players.rs` names mean "in turn order from the active player" (`turn_order_from`), so a loop over
`(players)` is APNAP (101.4) with no special case for the number of players.

**`cv`, the characteristics view.** Every family function takes `cv: &dyn Fn(ObjectId) -> Option<Arc<Chars>>`. It
is `Game::chars` (the projection) for ordinary evaluation, but when the layer system itself evaluates a static
ability's set or condition (613), it is the **partial projection** being computed. This keeps a static's `affect`
set consistent with the layer it is in (611.3, 613.8) without reading the projection it is still building.
Callers that need an object that may be gone pass `chars_or_lki`.

**The `Game` cells.** A few `Cell` fields change what an evaluation means, set around a call and restored on drop:
`departed` (`with_departed`: history reads include players who left, 800.4i), `hypothetical` (an object judged as
being on the battlefield, 614.12), `casting_probe` / `target_probe` (a card judged as the spell it would become),
`projecting` (`counters_on` reads a departed object as having no counters while the projection is computed, but
as it last existed for a resolving program), `x_probe` (X of a spell being priced). Adding a read that changes
meaning during these must respect them.

## Predicates {#engine.interp.predicates}

Status: **Built**, `interp/predicates.rs`.

`Game::matches_in(cv, ctx, env, id, pred)` is whether one object satisfies a `Pred`; `matches` uses the current
projection. A predicate is a pure function of `(ctx, env, view, game)`: an `And`/`Or`/`Not` tree over leaves.

- **No view, no match.** The first line is `let Some(c) = cv(id) else { return false }`: an object the view does
  not know matches nothing. Callers that must judge a departed object pass a view that falls back to LKI
  (`chars_or_lki`, or the `last` closure `Was` builds), and `Was(obj, pred)` is exactly that.
- **Two kinds of leaves.** Characteristic leaves (`Type`, `Subtype`, `Power`, `Color`, `Has`, `ManaValue`, ...) read
  `c` from the view. State leaves (`Tapped`, `Token`, `FaceDown`, `Transformed`, `OwnedBy`, `AttachedTo`,
  `Equipped`, `Modified`, `Enchanted`, ...) read the object, and **where it has left, its LKI** (`state.lki`),
  since a view of printed or projected characteristics does not have these facts (608.2h).
- **`it` in comparisons.** `Power(op, x)`, `ManaValue(...)` evaluate `x` with `it` set to the object checked unless
  an enclosing `affect` already set it, so "toughness greater than its power" reads naturally.
- **Probes.** `CastFrom`, `Spell`, `FaceDown`, `Targets` consult `casting_probe`/`target_probe` so a card in hand
  can be priced as the spell it would become (cost reduction "spells you cast ...").
- **Pred::Param** evaluates an expression to a `Pred` value and matches that (keyword arguments).
- `def_matches` (in `mod.rs`) is the small subset (types, supertypes, subtypes and combinations) that works on a
  card definition without a game object: card names (201.4).

### Turn history patterns {#engine.interp.history}

Status: **Built**, `interp/predicates.rs` (`turn_matches`, `count_turn_matches`), `interp/expressions/history.rs`.

`this-turn`, `last-turn`, `this-game` and `:nth` count the log events that match a trigger-style `EventPattern`
(`engine.triggers.*`) between two log positions (turn boundaries are `TurnBegan` events; undone events are skipped).
The pattern matcher is the same one triggers use, with the view switched to `Seen::History`.

The objects of an old event cannot be read as they are now (608.2i: "look back in time"). `turn_matches` supplies,
for each matching event, the object **as the event found it**, in this order:

1. The event's **witnesses** (`state.witnesses(event id)`): a snapshot recorded with the event.
2. For a permanent that left: its **LKI** (`state.lki`), kept for the turn.
3. For one that entered: how it **entered** (`state.entered_as`), recorded after its batch, else its stand-in.
4. For an object that moved: the **card it became** (`base_chars`: **printed**, never the projection).

Step 4 is deliberate: history is read while the projection is being computed (a static ability's condition), and
re-entering the projection would recurse forever. A stand-in is a printed approximation; witnesses and LKI are the
exact record.

Players who have left the game are included while history is read (800.4i): `with_departed` sets a flag, and a
`SomePlayer`/`MaxOver` over departed players counts them only if the body actually read history
(`history_read`), never for what they are now.

## Targets {#engine.interp.targets}

Status: **Built**, `interp/mod.rs` (`target_candidates`), `interp/exec.rs` (new targets).

`target_candidates(g, ctx, env, from)` is the one function that says what may be targeted: the candidates of a
target set (players for "any target", objects, or both), minus what is not legal for **this source** by
`ctx.this` and `ctx.you`:

- A spell or ability is never a legal target of itself while on the stack (115.5); an ability's source may be.
- Hexproof (702.11b, c), protection (702.16b, j), `hexproof-from`, `can't-be-targeted-by`, read through
  `legal_mods_env` (the same modifications the layer system collects). The **source** is read through
  `chars_or_lki` when gone (113.7a, 608.2h); the controller is forced to `ctx.you` since the source may no longer
  be controlled by whoever controls the ability (113.8).
- Turn order is APNAP (`turn_order_from(active)`).

The same function is used when casting (601.2c), when resolution rechecks (608.2b), when changing targets
(115.7: `ask_new_target` also removes what a "another target" slot already names, 115.7d) and for "could target"
predicates (`CouldTarget`, 707.10d). One definition keeps casting and resolution from disagreeing.

## Last known information vs projected characteristics {#engine.interp.lki}

Status: **Built**.

Rule 608.2h: an effect that needs information from a specific object uses **current** information if the object is
in the public zone it was expected to be in, otherwise its **last known information**. The code implements this as
a lookup rule, not a mode:

| Read | Source |
|---|---|
| characteristics (power, types, colors, abilities) of an object that exists | `Game::chars` through `cv`: the **projection** (`engine.chars.*`) |
| the same of one that left | `state.lki(id).chars` (and `.power`, `.toughness`, `.counters`, `.attachments`, `.attached_to`, `.memory`, `.tapped`, `.face_down`, `.spell`) |
| names, mana value, counters, controller, owner | the same pair: view first, LKI when `None` (`power_or_lki`, `controller_or_lki`, `name_or_last`) |
| the stack data of a spell or ability that left the stack | `stack_data_or_lki` |
| something that did not happen to an object but to a game (turn history) | the log, objects as witnesses/LKI/printed (`engine.interp.history`) |
| "something that happens now" (`projecting`) | live state only: a departed object has **no** counters (Gutter Grime's Oozes become 0/0 when it leaves) |

The pattern in code: `cv(id).or_else(|| state.lki(id).map(...))`. Which of the two a read uses is decided per
expression and per leaf, not globally, and each cites its rule where it is non-obvious. When adding a read of an
object, ask: can it be gone by the time the program runs? If yes, it needs the LKI fallback, and a test that
removes the object first (the tests named in `cargo cr 608.2h` are the template).

Two exceptions are intentional: `Holds(obj, pred)` is the "is now" form (false if the object is gone), `Was(obj,
pred)` the "last existed" form; and a **continuous effect computed now** (`projecting`) must read the object as it
is, gone, not as it was.

## Traps {#engine.interp.traps}

Status: **Built**. Each entry is a way the code has gone wrong or nearly did.

1. **A moved object is a new object (400.7).** After a `Move` the old id names nothing in the new zone. `as` on a
   move binds the new ids (`Capture::Moved` reads `Move{new}`). An effect that "returns it" must use the captured
   binding, not the old reference; `NewObject(x)` follows the move for a trigger on the old object (400.7e, f: public
   zones only, `state.follow(id, Why::NewObjectForm)`). A hidden-zone capture is flagged in checked mode.
2. **Reading a moved object through the view returns `None`, not "stale".** `cv(old_id)` is `None` after the move
   and `matches_in` returns false; code that reads a possibly-moved object must fall back explicitly.
3. **Illegal targets (608.2b).** Resolution (`cast/resolve.rs`) rechecks each slot with `target_candidates` and
   **rewrites the binding**: a single-target slot becomes `Value::None`; a multi-target slot is reduced to the legal
   ones. The program then runs normally and its verbs see `None`/empty and do nothing, which is the rule's "won't
   be affected". If every target of every slot is illegal the program does not run at all (spell to graveyard,
   ability removed). So **verbs and expressions must treat `None` and an empty set as "nothing", never as an
   error**; `live()`, `.objects()` and `.int()` all do. The fizzle decision is in `engine.casting.*`, not here.
4. **An effect sees a snapshot (608.2h).** Information is determined **once**, when the effect is applied: `let`,
   `for-each` items and `Effect` values are fixed at that point. Do not re-evaluate an expression later in the
   same program to learn "how many were there".
5. **`env` is cloned on every statement and every frame suspension.** `exec` clones `env` and `Call(Frame::Program(
   f.clone()), ...)` clones the whole frame. This keeps frames immutable snapshots but costs proportional to
   program size per statement; do not hold large data in `Value`s.
6. **Re-running statements.** A statement that asks several questions re-runs from the top (`engine.interp.wait`).
   Any side effect it does before the question is done twice unless it is guarded. `library_order` and `token_attacks`
   are the model: they compute and return `Err(Next)` before anything is proposed.
7. **Scope has no depth.** A slot is written wherever the program assigns it; a loop variable's last value remains
   visible after the loop. The compiler must not reuse a slot for two meanings (`language.*`).
8. **Verbs must not mutate.** Writing to `self.state` from a verb skips replacement and prevention and the log.
   The few `state.apply` calls are listed in `engine.interp.verb-rules` and change only how an object will enter.
9. **Departed players.** `players_now()` and the `departed` cell make `Opponents` and `Players` include players who
   left only inside a history read; reading life totals or targets through it is wrong.
10. **A `Bool` is `truthy` only as `Bool(true)`.** An `Int(1)` is not true. Comparisons and connectives return `Bool`;
    a count used as a condition needs an explicit `Compare`.
