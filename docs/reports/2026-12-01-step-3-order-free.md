# Step 3: when IR comparison may ignore order (2026-12-01)

Master plan, phase 1, step 3. A read-only agent classified every order-carrying list of the IR against
the kernel code that reads it, and measured the effect on the blind pairs on record (scripts in the
session scratchpad `step3/`). **The owner approved points 1–4 below on 2026-12-01.**

## Measurement

1,165 blind pairs on record (82 folders: `target/census-dup/*`, `target/probe-dup/h*`,
`target/census-blind/*/blind`, and 31 folders kept only in old session scratchpads, see below).
1,136 compile on both sides (647 blind files needed only step 1b's `_` for unread names); 676 identical,
460 differ today.

| normalization | equal | gain |
|---|---|---|
| none | 676 | – |
| order-free lists, commutative operators, bindings renumbered by first use | 694 | +18 (all `Pred::And` order) |
| + flattening and/or, unions and zones sorted | 694 | 0 |
| + let-inlining under the execution-order condition (608.2h) | 710 | +16 |
| + dropping fields the kernel never reads (`Choose.hidden`, `purpose`, `onto`) | 725 | +15 |

411 remain: different forms, not orders (e.g. `choose` exactly 1 vs up to 1, 7 pairs; `together` around
one `for-each` vs a bare one, 8, one event batch vs one per player; `exists` vs `count > 0`, 2: `exists`
skips phased-out permanents; `move :under` left out vs `(owner-of x)`, 6). Those are step-2 material and
step 5's to judge.

## Approved (owner, 2026-12-01)

1. **A small normal form, in Rust, over the IR** (not its Debug text), used for IR comparison and for
   step 4's derived language version. It sorts these lists, proven order-free from the kernel code:
   - `Pred::And`/`Or`, `Expr::And`/`Or` (pure all/any: `interp/eval.rs` 1143-1144, 599-600;
     `interp/mod.rs` 468-469; `cast/mod.rs` 430-431);
   - type, supertype, subtype and color modifications (extend+sort+dedup, contains/retain, bitmask:
     `chars.rs` 1465-1546) and `CardDef.colors` (bitmask, `chars.rs` 520-524);
   - `ManaSpec::OneOf` and `ManaSpec::Colors` (masks: `cast/mana.rs` 344, 347, 1473);
   - `Target.other_than` (only `contains`), `CostPart::OneOf` (the player chooses, 601.2b);
   - commutative operators: `Expr::Add`/`Mul`; `Compare(op, a, b)` = `Compare(flip op, b, a)`;
   - inside one `affect` (and copy exceptions, token-copy exceptions, mana riders): modifications are
     grouped by layer (`chars.rs` 1284 applies one layer per pass), and within a layer only commuting ones
     are reordered: the Add* type/subtype/color mods, `ModifyPt`, `AddAbility`/`Grant`/`GrantOwn`/
     `AbilitiesOf`. Set*/Remove*/`NoCreatureTypes`/`LoseAbility`/`LoseAllAbilities`, two `SetBasePt`,
     `CopyOf`, `Control` keep written order (613.6, 608.2c; a card relies on it: `LoseAllAbilities` then
     `AddAbility`, both layer 6);
   - bindings renumbered by first use (`Program.binds` permuted to match).
2. **Not now:** let-inlining (kernel-dependent, +16) and dropping unread fields (+15; hosts use
   `:hidden`).
3. **Stay ordered** (unsure, 0 pairs each): `Expr::Union` and `Objects.zones` (the kernel keeps first-seen
   order, visible in library order 401.4, `for-each` order and `.first()` readers); `Cost.parts`
   (`afford` reserves sources in list order).
4. The 411 remaining differences go to step 5 and step-2-style merges, not to normalization.

## Built (2026-12-01)

- **The normal form**, `crates/tcg-ir/src/normal.rs`: `normal::card(&CardDef) -> CardDef` and
  `normal::ability(&Ability) -> Ability`, exactly points 1–3 above. The order is the IR's derived `Ord`
  (added to every IR type), never its `Debug` text; a list is sorted first as if all its bindings were
  equal, so a renaming doesn't reorder it, then sorting and renumbering repeat until neither changes
  anything. Bindings are renumbered per ability (its programs, cost, pattern and options share one
  environment); a token's or emblem's definition is a card of its own. A nested program's `binds` (a
  delayed or reflexive trigger's, a replacement's, a prefix of the whole environment) keeps its own slots
  in the new order. The layer of a modification moved from the kernel to `tcg-ir` (`Mod::layer`, `Layer`,
  `LAYERS`; 613.1), the kernel calls it: no behaviour change.
  - Choices the approval didn't make, taken conservatively: lists of types and colors are sorted, not
    deduplicated; `AllCreatureTypes` is not among the commuting modifications (the approval names the
    Add* ones); modifications of no layer keep their written order, after the layered ones.
- **The tool**: `tcg ir --normal FILE…` prints the normal form; `scripts/census-blind.py --compare [--list]
  DIR…` compares blind files with `cards/oracle` through it (also counting the plain IR). The
  card-conversion skill's blind check points to it. `tcg ir` without `--normal` is unchanged (its output
  over `cards/oracle/*.card` is byte-identical before and after).
- **Tests**, `crates/tcg-harness/tests/it/normal_form.rs`: 11 pairs that normalize equal (10 of them
  differ as compiled: `and`/`or` of predicates and conditions, commuting layer-6 modifications, two
  layers swapped, a type list, `<`/`>`, `<=`/`>=` with bindings, `+`, `*`; plus renamed bindings), 8 that
  stay different (statements, `lose-all-abilities`/`add-ability`, targets, two `set-base-pt`, union
  members, `set-types`/`add-types`, `-`, `<` reversed), and the whole corpus: the normal form is a fixed
  point and leaves the compiled IR untouched.
- **The old blind files are committed**: the 31 folders of the two old scratchpads (719 files) are in
  `cards/census/blind-2026-11/` with a README of where each came from; 421 got step 1b's migration (`_`,
  or an optional name left out), 2 are still refused, all put in the canonical layout (`tcg fmt`).

**Recompared** (all 82 folders; the 51 under `target/` as scratch copies with the same migration):

    python3 -I scripts/census-blind.py --compare cards/census/blind-2026-11/* <migrated copies of
        target/census-dup/*, target/probe-dup/h*, target/census-blind/*/blind>

| | pairs |
|---|---|
| pairs (same blind text once) | 1,164 |
| compile on both sides | 1,157 (3 blind refused, 4 cards no longer in `cards/oracle`) |
| equal as compiled | 687 |
| equal in normal form | **705** (+18) |
| still different | 452 |

The proposal measured 676 → 694 with its prototype; this run compiles 21 more pairs (the migration also
leaves out optional names) and gains the same 18. Of the 452 left, the prototype's further levels, not
approved, would make 16 equal by inlining `let`s and 15 more by dropping unread fields; the other 421
differ in form (a binding more or less, `choose` exactly vs up to, `:hidden`, a replacement written as
`modify` vs `instead`, …): step 5's and step-2-style merges' to judge (point 4).

## Order matters (kept as written)

`Static.rules`/`Effect.rules` (rule index in the instance key, `chars.rs` 809, 868, 1013, 1110);
`Header.targets` (601.2c; later slots refer to earlier ones; 115.7); program bodies and branches
(608.2c); `Together` (decisions in order, events batched at the end; 101.4); `AddPhases` (500.8);
`ChooseNumber.options` (the index is the value); keyword and grant arguments (positional);
`CardDef.abilities` (indexed by grants and links, 607); `CardDef.halves` (left, right);
`ReplaceAction::Modify` changes (a `To` drops queued companions; two `Amount`s, the last wins).

## Found on the way

- Most blind files on record are not committed: 31 folders of the 2026-11-24 runs live only in old
  session scratchpads (`b956a2b5…`, `9bf9f805…`). Step 4's backfill must bring them into the repository.
- Equality is relative to the kernel: Livaan's live X, judged wrong in census c1, is equal today only
  because `effect` now locks amounts (`interp/exec.rs` 316-328). Step 4 records the kernel commit.
