The main issue: three suspendable runtimes

You’d have three separate interpreters:

the kernel frame interpreter (turns, casting, combat);
the new bytecode VM (effects and costs);
the replacement step as a kernel frame that can suspend inside a Propose coming from the VM.

The nesting is real. The VM waits on a Propose, the Propose waits on a replacement Decide, and all of that can happen inside a cost payment inside the casting journal. With two machines you get two snapshot formats, two ways of hooking into the journal, and a seam between them where resume bugs collect.

Option A: one continuation stack, two instruction sets. Kernel frames and VM frames push onto the same stack, Decide and Propose are the only ways to suspend, and the journal sees one thing. This is the minimum.

Option B: the kernel procedures are VM programs too. The 601.2 casting procedure, combat, and the turn sequence become prelude bytecode. Then the cost and turn-structure projections modify data (which steps run, which costs apply) rather than branches in Rust. Split Second, “cast without paying”, Mindslaver and extra phases become ordinary rule objects instead of kernel special cases. Arena’s GRE is roughly this. The cost: you lose Rust’s type checking in the kernel and need a well-tested prelude.

I’d do A now and design the instruction set so that B is possible later.

Do you need bytecode?

Flat bytecode is justified as snapshot-safe and resumable. But a tree-walking interpreter over the IR with an explicit continuation (a path index into the tree plus the registers) is just as snapshot-safe, and it drops:

a compiler stage;
the mapping from bytecode back to IR spans for debugging;
a second representation that the renderer doesn’t see.

Running effects is also unlikely to be your hot path. legal() and the projection are. I’d keep IR plus a continuation and lower to bytecode only when profiling shows a need. Defining the VM state (registers, loop stack, pending decision) is the valuable part, and it works the same either way.

Where rule objects come from is circular, and the spec should say so

Statics produce rule objects. But abilities are themselves projected characteristics: layer 6 adds and removes them. So the set of active rule objects depends on the projection, which depends on the rule objects. Humility and Opalescence are the visible symptom, but the circularity is general:

Rule-object instantiation has to happen inside the layer loop. Statics granted or removed in layer 6 change what applies in layer 7 and in the projections that follow (costs, legal actions, game-rule modifiers).
The listener index has the same problem. Triggered abilities granted by an Aura or by layer 6 must be registered from projected abilities, not from the DefRef’s compiled output. Right now §3.3 looks like it indexes compiled definitions.
Keywords as prelude macros. The expansion must run when rule objects are generated from the projected ability set, not at compile time. Otherwise “loses flying”, “creatures with flying” and protection queries see the expansion instead of the keyword. ADR-004 suggests you intend this; make it explicit in §2.1.

Write the order between projections as an explicit DAG: base → layers 1–6 → instantiate rule objects and listeners → layer 7 → costs / legal actions / turn / game rules.

Event pipeline
Some events are diffs of the projection, not mutations. A control change from a layer-2 effect, phasing, an object starting or stopping matching a selector: none of these goes through apply, yet triggers like “whenever you gain control of…” need them. After recomputing, diff the fields triggers care about (controller, at least) and emit synthetic events. Otherwise “apply is the only writer” is true but “every change is an event” is false.
Every write needs an event type, including designations (monarch, day/night), “becomes the target of”, and changes to objects on the stack. Enforce it structurally: only the apply module can mutate base state (private fields).
Events need an identity. Replacements rewrite events (dies → exile), and “each replacement applies at most once” (614.5) needs a lineage ID that survives the rewrite. Put it in the event envelope now; it’s painful to add later.
Projections and caching

Fine-grained invalidation through read/write sets (P10) is the most bug-prone part of the design, and the characteristics projection reads nearly everything. Alternative: an epoch counter. Every apply batch bumps it, and each projection recomputes lazily once per epoch. The cost is O(relevant rules × objects) per batch, which is small for your game sizes. Since you already have the P11 from-scratch oracle, start coarse, measure, and refine only the projections that show up in profiles.

Rule-object lifetimes

Durations (“until end of turn”, “for as long as you control ~”, “until ~ leaves the battlefield”) are listeners that remove a rule object. Model them with the same mechanism as delayed triggers (603.7). Then rule objects have one kind of lifetime, an event-driven expiry, and “until end of turn” is just a listener on the cleanup step.

Smaller points
Compiled statics are templates, instantiated at runtime with source, timestamp and bindings. Say so in §2.2, because DefRef::Copy and granted abilities depend on it.
One expression evaluator shared by the VM, selectors and rule objects, and pure. It reads projected state only up to the current layer stage.
CostProg → cost programs: good. A cost program should return a binding environment, not just succeed or fail, so the effect can read X and “the sacrificed creature” without special plumbing.
Decisions to make first