# Code map

Where things are, for people and for agents: read this first, then open only the files it
points to. The "Where is…" index is hand-written; the file list below the marker is generated
by `scripts/code-map.py` (the commit gate fails when it's stale). Each source file starts with a
`//!` doc saying what it owns and which rules it implements; a file past ~800 lines is split by
concern with `scripts/split-module.py` (a checked pure move).

## Where is…

| Concept | Where (crate `src/`) |
|---|---|
| The public game API: `Game::new`, `legal`, `respond`, `pending`, views | kernel `game.rs`; decisions, reasons, responses: `protocol.rs`; views per audience: `view.rs` |
| Game flow: start and mulligans, turns and steps, combat, state-based actions | kernel `frames/` (`start`, `turn`, `attack`, `sba`); dispatch: `frames/mod.rs` |
| Casting and activating | kernel `cast/announce.rs` → `casting.rs` → `pay.rs` → `resolve.rs` |
| What can be cast or activated now, and why not | kernel `cast/check.rs` |
| The mana math: sources, affordability, Hall's condition | kernel `cast/mana.rs`; mana abilities: `cast/abilities.rs` |
| Events: kinds, applying one, the pipeline after a batch | kernel `event.rs`, `state/apply.rs`, `frames/events.rs` |
| Replacement and prevention (614, 615) | kernel `replace.rs` |
| Triggered abilities (603) | kernel `triggers.rs` |
| Characteristics and the layers (613) | kernel `chars.rs` |
| Combat declarations as a whole (508, 509) | kernel `combat.rs`, with `frames/attack.rs` |
| Running card programs: expressions, statements, verbs | kernel `interp/` (`eval`, `exec`, `verbs`); values: `value.rs` |
| The state, its hash and snapshots | kernel `state/` (`mod` types, `access`, `apply`, `encode`) |
| The card database and the capability gate | kernel `db.rs` |
| The card language: reader, compiler, prelude | lang `reader.rs`, `compile/`; `cards/prelude.card` |
| The IR the compiler produces | ir `prog.rs`, `lib.rs` |
| The simulator session (what the web page talks to) | play `lib.rs` (commands), `play`, `auto`, `labels`, `log`, `view`, `replay` |
| Tests | harness `lib.rs` (`scenario`, `Driver`); `crates/tcg-harness/tests/it/` (one file per set); `crates/tcg-play/tests/` |
| Rules lookups and notes | `cargo cr` (crate `tcg-cr`); notes in `docs/cr/annotations.json` |
| Bug reports from the simulator | the page's 🐞 Report (`web/src/components/Report.svelte`) → `reports/*.json` (the dev server, `web/vite.config.ts`); `scripts/reports.py` (list, show, replay, done) |
| Debugging a slow or stuck run | `TCG_TRACE=1` (`kernel/stats.rs`, `play/trace.rs`); `crates/tcg-play/tests/inspect.rs` |
| The dev loop | `scripts/check.sh` (quick, commit, bench); `scripts/split-module.py`, `scripts/code-map.py`, `scripts/repoint-cr-notes.py` |
| The Oracle-text compiler (fragarach) | `fragarach/`: grammar `grammar/*.gf`; Haskell `src/` by layer (`Refs`, `Core`, `IR`, `Say`, `Engine`), the binary `app/`; Python harness `harness/`; entry `tcg fragarach` (cli `fragarach.rs`); toolchain `env.sh`, `bootstrap.sh`; outputs `target/fragarach/` |

<!-- generated: scripts/code-map.py -->

## Files

### tcg-base

- **`src/arena.rs`** (169 lines): Generational arena (arch: engine.foundations.arena).
  - types: `Id`, `Slot`, `Arena`
  - fns: `canon`, `default`, `new`, `len`, `is_empty`, `insert`, `get`, `get_mut`, `contains`, `remove`, `iter`, `ids_are_never_reused`, `free_slots_are_reused_last_freed_first_and_iteration_is_in_slot_order`, `exhausted_generation_retires_the_slot`
- **`src/canon.rs`** (175 lines): Canonical encoding: the byte form every hash and every cross-platform comparison is computed over (arch: engine.foundations.canon).
  - types: `Sink`, `Canon`
  - fns: `bytes`, `u8`, `u16`, `u32`, `u64`, `u128`, `i32`, `i64`, `bool`, `len`, `str`, `tag`, `ty`, `canon`, `enc`, `fixed_little_endian_widths`
- **`src/lib.rs`** (28 lines): Deterministic foundations of the engine (arch: principles.determinism, engine.foundations).
- **`src/rng.rs`** (128 lines): PCG64: the PCG XSL-RR 128/64 generator of pcg-c (`pcg_setseq_128_xsl_rr_64`).
  - types: `Pcg64`
  - fns: `new`, `step`, `next_u64`, `below`, `shuffle`, `parts`, `from_parts`, `pcg_c_reference_output`, `below_reference_sequence`, `shuffle_reference_vectors`, `below_one_is_zero_and_parts_round_trip`
- **`src/siphash.rs`** (120 lines): SipHash-2-4 with 128-bit output (Aumasson & Bernstein; reference implementation github.com/veorq/SipHash), streaming.
  - types: `Hash128`, `SipHasher128`
  - fns: `fmt`, `default`, `with_key`, `round`, `compress`, `write`, `finish`, `bytes`

### tcg-cli

- **`src/fragarach.rs`** (48 lines): `tcg fragarach setup | build | measure | draft`: the one entry to the Oracle-text compiler in `fragarach/` (arch: fragarach.entry).
  - fns: `run`, `main`
- **`src/main.rs`** (707 lines): `tcg pool | run | bench`
  - fns: `raw_mismatches`, `printed_value`, `flag`, `main`
- **`src/verify.rs`** (910 lines): `tcg verify`: the per-card verification record, `cards/verify/` (master plan step 4; `docs/reports/2026-12-02-step-4-record-proposal.md`, decided 2026-12-02; …
  - types: `Row`, `Ctx`, `Names`
  - fns: `col`, `invalid`, `read_record`, `latest`, `field`, `write_run`, `today`, `git`, `new`, `compile`, `hash`, `row`, `card_files`, `corpus`, `about`, `stem`, `names`, `add`, `opt`, `positional`, `main`, `record`, `gate_now`, `gate`, `subject`, `changed_rows`, `scenarios`, `strings`, `xmage`, `variants`, `stale`, `drafted_is_empty_or_fragarach_at_a_commit_with_a_tier`, `files_of_13_and_14_columns_both_read`

### tcg-cr

- **`src/lib.rs`** (440 lines): The Comprehensive Rules as a queryable database.
  - types: `Kind`, `Entry`, `GlossaryTerm`, `Rules`, `Note`, `Notes`
  - fns: `re`, `rule_line`, `parse`, `add`, `find`, `get`, `mentions`, `subtree`, `ancestors`, `text_hash`, `load`, `save`, `get_or_insert`, `scan_test_citations`, `collect_rs`, `tests_by_entry`, `hierarchy_and_irregular_lines`, `citations_expand_ranges`, `hash_is_fnv1a_64`, `real_cr_parses`
- **`src/main.rs`** (457 lines): `tcg-cr` (alias `cargo cr`): query and annotate the Comprehensive Rules.
  - types: `Args`, `Ctx`
  - fns: `parse`, `value`, `all`, `flag`, `load`, `entry`, `tests`, `save`, `heading`, `line`, `write_note`, `show`, `search`, `refs`, `term`, `annotate`, `status`, `check`, `rehash`, `reset`, `run`, `main`

### tcg-derive

- **`src/lib.rs`** (158 lines): `#[derive(Canon)]`: the stable encoding of a type (`tcg_base::Canon`; master plan step 4, `docs/reports/2026-12-02-step-4-record-proposal.md` §2).
  - types: `Attrs`
  - fns: `derive_canon`, `attrs`, `body`, `expand`

### tcg-golden

- **`src/lib.rs`** (92 lines): The golden game: a fixed setup played by a fixed random agent.
  - fns: `card`, `golden_game`, `golden_hash`
- **`src/main.rs`** (7 lines): Prints the golden hash (hex), to compare with the wasm32 build (`scripts/golden-wasm.mjs`).
  - fns: `main`

### tcg-harness

- **`src/lib.rs`** (736 lines): Runs games: the card pool (vanilla cards from `cards/raw/`, everything else compiled from `cards/oracle/` with the prelude), a deterministic random agent, random setups, and a …
  - types: `Skip`, `Driver`, `Spec`, `SetCard`
  - fns: `repo_root`, `parse_raw`, `vanilla_pool`, `oracle_pool`, `oracle_pool_skipping`, `pool`, `slug`, `named_pool`, `scenario_pool`, `keywords`, `db_skipping`, `db`, `random_setup`, `random_setup_n`, `random_commander_setup`, `pool_of`, `random_setup_among`, `random_response`, `par_seeds`, `par_seeds_on`, `play_out`, `start`, `pending`, `decider`, `answer`, `pass_until`, `find`, `pay`, `owed`, `cast`, `activate`, `tap_for_mana`, `scenario_start`, `scenario_start_n`, `scenario_with`, `scenario_with_n`, `scenario_start_db`, `scenario`, `scenario_n`, `set_status`
- **`src/xmage.rs`** (2590 lines): Running translated XMage card tests (`scripts/xmage-import.py`, `tcg xmage`): an outside oracle written from real games (docs/archive/opinions/engine-and-calibration.md, review …
  - types: `Outcome`, `Tgt`, `Act`, `Defender`, `Action`, `Choice`, `Dialect`, `Asked`, `Run`, `Assert`
  - fns: `items`, `text`, `who`, `players_named`, `defender_of`, `step`, `order`, `num`, `name_opt`, `names_match`, `unlock_text`, `land_named`, `face_up_named`, `face_up_text`, `adventure_named`, `back_named`, `norm`, `mana_text`, `cost_text`, `phyrexian_part`, `entwined_spell`, `spell_mode_of`, `copies_mask`, `ability_matches`, `mana_specs`, `spec_mask`, `adds_mana_of`, `same_cost`, `fold`, `spelled`, `test_name`, `run`, `label`, `questions`, `describe`, `player_name`, `run_full`, `run_logged`, `parse_assert`, `eval_assert`

### tcg-ir

- **`src/creature_types.rs`** (373 lines): 205.3m: every creature type, in the card language's spelling (lowercase, a two-word type hyphenated: `time-lord`), sorted.
- **`src/lib.rs`** (431 lines): IR v2 card definitions (arch: language.ir-and-compiler).
  - types: `CardType`, `Supertype`, `ManaCost`, `CardDef`
  - fns: `parse`, `name`, `is_permanent`, `fmt`, `reduced_by`, `add`, `color_bits`, `mana_value`, `has_type`, `normalize`, `mana_costs`, `reduced_by_mana`, `type_names`
- **`src/normal.rs`** (393 lines): The normal form of the IR (master plan, step 3; `docs/reports/2026-12-01-step-3-order-free.md`, "Approved"): two cards whose normal forms are equal mean the same, for …
  - types: `Layer`, `Names`, `Fix`, `Find`, `Erase`, `Sort`, `Collect`, `Apply`
  - fns: `card`, `ability`, `norm_card`, `scope`, `layer`, `commutes`, `erased`, `sort_list`, `before`, `flip`, `norm_mods`, `keywords_named`, `faces`, `with_values`, `pred_reads`, `bind`, `pred`, `expr`, `mods`, `modif`, `target`, `cost_part`, `mana`, `binds`, `renumber`
- **`src/prog/abilities.rs`** (226 lines): Abilities (arch: language.ir.families): spell, activated, triggered, static and the rest, with their options.
  - types: `ActivationOpts`, `Ability`, `AbilityKind`, `TriggerOpts`, `TriggerAction`, `StaticOpts`
  - fns: `unhidden`, `fmt`
- **`src/prog/costs.rs`** (187 lines): Costs (118, arch: language.ir.families): mana and the other cost parts.
  - types: `CostPart`, `Cost`
  - fns: `alt_bound`, `unbound`, `binds_of`
- **`src/prog/expressions.rs`** (305 lines): Expressions (arch: language.ir.families): values computed from the game.
  - types: `Expr`, `Among`, `TotalOf`, `ValueDomain`
- **`src/prog/mod.rs`** (82 lines): IR v2 programs (arch: language.ir.families).
  - types: `Bind`, `BindKind`, `ZoneName`, `ColorIndex`
- **`src/prog/modifications.rs`** (329 lines): Modifications (613): what an `affect` or an effect changes.
  - types: `Mod`
- **`src/prog/patterns.rs`** (249 lines): Event patterns (arch: language.ir.families): what triggers and replacements match.
  - types: `EventKind`, `PhaseName`, `StepName`, `PatCause`, `EventPattern`, `ZoneSet`, `Change`
  - fns: `new`
- **`src/prog/predicates.rs`** (151 lines): Predicates (arch: language.ir.families): conditions on objects and players.
  - types: `Cmp`, `Pred`
- **`src/prog/rules.rs`** (89 lines): Rules of a static ability or an effect (arch: language.ir.families): what they do and how long they last.
  - types: `ReplaceAction`, `Rule`, `Duration`
- **`src/prog/statements.rs`** (361 lines): Statements (arch: language.ir.program): programs, their headers and targets, and control flow.
  - types: `Count`, `Stmt`, `Target`, `Purpose`, `WhenSpent`, `Header`, `Program`
  - fns: `fmt`
- **`src/prog/verbs.rs`** (354 lines): Verbs (arch: language.ir.families): the statements that change the game.
  - types: `Place`, `MoveCause`, `ManaSpec`, `Verb`, `ManaLasts`
- **`src/stable.rs`** (165 lines): The hashes of the per-card verification record (master plan step 4; `docs/reports/2026-12-02-step-4-record-proposal.md` §2, decided 2026-12-02).
  - fns: `hash64`, `keywords_named`, `card_hash`, `hex`, `empty`, `card`, `kw`, `pinned`, `keywords_followed`, `keywords_in_tokens`, `normal_form_hashed`
- **`src/subtypes.rs`** (24 lines): 205.3i: the land types, in the card language's spelling (lowercase, a two-word type hyphenated: `power-plant`; Urza's is `urzas`, as the cards write it), sorted.
- **`src/walk.rs`** (1070 lines): The walk over the IR: every part of an ability, in written order, children before the node's own hook.
  - types: `Pass`, `Walk`, `Visitor`, `Visit`, `Any`, `Any`
  - fns: `bind`, `card`, `token`, `binds`, `pred`, `expr`, `mods`, `modif`, `target`, `cost_part`, `mana`, `mana_cost`, `verb`, `pattern`, `ability`, `walk`, `visit`, `visit_card`, `any_expr`, `any_verb`, `reads_binding`

### tcg-kernel

- **`src/cast/abilities.rs`** (162 lines): Mana abilities (605.3b: they resolve immediately, no stack) and ignoring a static effect where allowed (116.2d).
  - fns: `step_mana_ability`, `ignorable`, `step_ignore`
- **`src/cast/activate.rs`** (221 lines): Whether an activated ability can be activated (602.2, 602.5): its restrictions and the candidates for its cost.
  - fns: `part_filter_reads_x`, `activation_forbidden`, `most_x_of_parts`, `filter_x_payable`, `cost_candidates`, `activatable`
- **`src/cast/announce.rs`** (333 lines): Starting to cast or activate (601.2a, 602.2): the frames, and the target slots of what is being cast, an Aura's from its enchant ability included (303.4a, 702.5d).
  - fns: `begin_cast`, `begin_activate`, `begin_trigger`, `begin_cast_paying`, `begin_cast_free`, `free_faces`, `castable_faces`, `judged_as`, `free_mode`, `frame_targets`, `frame_header`, `header`, `enchant_pred`, `card_additional_cost`, `enchant_players`, `targets_of`, `aura_targets`
- **`src/cast/casting.rs`** (1377 lines): Casting and activating, step by step (601.2a–i, 602.2): modes, X, targets one slot at a time, divisions, and the answers to each of those questions.
  - fns: `modes_single`, `modes_all`, `step_cast`, `is_crime`, `target_whose`, `finish_slot`, `abandon_cast`, `handle_cast`, `optional_costs`, `chooses_opponent`, `repeatable_cost`, `times_payable`, `gift_opponents`, `kicker_cost`, `multikicker`, `untapped_artifacts`, `kicked`, `times_kicked`, `once_permission`
- **`src/cast/check.rs`** (615 lines): Castability: what a player may do with priority (117.1a), and why not (601.3, 602.5): the checks, the ways and modes a card offers, and the total costs.
  - fns: `castable`, `cast_check`, `mode_check`, `land_face_down_check`, `begin_check`, `cast_forbidden`, `controls_legendary_hero`, `legendary_spell_blocked`, `casts_this_turn`, `way_check`, `targets_possible`, `some_mode_possible`, `x_targets_possible`, `frame_cost_parts`, `mode_set_legal`, `mode_sets`, `chosen_mode_costs`, `mode_targets_possible`
- **`src/cast/mana/afford.rs`** (911 lines): Finding a payment for a cost (601.2g-h, 118.3): the auto-payer's search over mana sources and the other cost parts.
  - types: `Tapped`, `Filter`
  - fns: `afford`, `afford_env`, `bound_pays`, `hall_with_filters`, `pays`, `one_of_ways`, `removable_counters`, `colors_mask`, `colors_of_mask`, `tap_slot`
- **`src/cast/mana/mod.rs`** (11 lines): The mana math (106, 605, 601.2g): which sources a player has, what each makes, and whether a cost can be paid (three-valued: payable, unpayable, unknown), by Hall's condition.
- **`src/cast/mana/sources.rs`** (816 lines): What mana can be made (106, 605): mana abilities and their sources, what each can produce, and the bounds used to judge an ability's output without running it.
  - fns: `sources_matter`, `spend_only_from`, `mana_potential`, `mana_on_hand`, `colors_on_hand`, `symbols_in`, `mana_abilities`, `could_produce`, `types_of`, `types_added`, `identity_only`, `amount_reads_cost`, `only_adds_mana`, `adds_only_mana_nested`, `fixed_mana`, `mana_growth`, `exact_units`, `wild_mana`, `wild_for`, `mana_bound_of`, `mana_bound_in`, `reads_now`
- **`src/cast/mod.rs`** (632 lines): Casting (601), activating (602), mana abilities (605), paying costs (601.2g–h, 118), resolving (608), and what `legal()` offers at priority (117.1a, arch: engine.mana.afford).
  - types: `Unplayable`, `Afford`, `Dividing`, `CastFrame`, `CastMode`, `Limits`, `CastFace`, `PayFrame`
  - fns: `rule`, `mode_applies`, `is_trigger`, `context`, `way_costs`, `owed`, `parts`, `env_of`, `source`, `new`, `hybrid_masks`, `plain_masks`, `unit_code`, `accepts`, `flexible_fit`, `source_from`, `m`, `same_kind`, `unit_from`, `is_mana_ability`, `library`, `names_library`, `adds`, `matching_not_greedy`, `snow`, `twobrid`
- **`src/cast/pay.rs`** (1223 lines): Paying a cost (601.2g–h, 118): activating mana abilities, spending mana, paying the other parts.
  - fns: `paying_pool`, `restriction_met`, `paying_colorless`, `fix_computed_mana`, `lock_cost`, `finish_pay`, `bind_paid`, `convokable`, `delvable`, `flexible_takes`, `generic_only_fits`, `mana_paid`, `spendable`, `source_still_needed`, `part_keeps_payment_possible`, `tap_power`, `gather`, `finish_gather`, `remove_among`, `counter_kinds_on`, `remove_for_cost`, `part_payable`, `step_pay`, `handle_pay`, `legal_pay`
- **`src/cast/permissions.rs`** (440 lines): Where a card can be cast or played from, and how (601.3, 305.1): permissions of the card, of effects and of the top of a library; face-down and face-up costs, doors, the commander.
  - fns: `top_permissions`, `top_permissions_down`, `spell_permission`, `may_play_land`, `play_from`, `permissions`, `foretell_cost`, `plot_timing`, `mod_permissions`, `commander_identity`, `commander_tax`, `unlockable_doors`, `turnable_face_up`, `morph_cost`, `aftermath_half`, `morph`, `face_up_cost`, `prepare_caster`, `own_permissions`
- **`src/cast/resolve.rs`** (373 lines): Resolving a spell or ability (608).
  - fns: `step_resolve`, `resolved`, `inherited_grants`
- **`src/cast/ways.rs`** (842 lines): The ways to cast a spell and what each costs (601.2b, 601.2f): alternative and additional costs, modes, and the total cost with its changes.
  - fns: `own_cost`, `add_cost`, `spell_program`, `spell_program_of`, `via_program`, `way_is`, `cast_modes`, `each_turn_limit`, `payable_modes`, `target_priced`, `could_target_matching`, `payable_modes_priced`, `mode_mana`, `payable_modes_with`, `has_several_costs`, `fix_cost`, `prospective_mana_cost`, `spells_have_probed`, `card_optional_costs`, `total_from`
- **`src/chars/abilities.rs`** (213 lines): An object's ability instances and the costs of its activated abilities (602.2b, 601.2f).
  - fns: `ability_cost`, `power_up_cost`, `powered_up`, `exhausted`, `ability_cost_change`, `grant_values`, `half_cost`, `instance_cost`, `ability_instances`, `card_abilities`, `power_up_name`, `exhaust_name`
- **`src/chars/base.rs`** (274 lines): The printed characteristics of an object: its card's face, a room's unlocked doors, a face-down object (708.2), a token's definition.
  - fns: `face_card`, `copied_card`, `face_of`, `room_chars`, `face_down_chars`, `base_chars`, `token_def_matches`, `card_chars`, `colors_of`
- **`src/chars/copy.rs`** (221 lines): Copiable values (707.2): copy effects, their exceptions, and what a token copy is made from.
  - fns: `unbestowed`, `recorded_copy`, `apply_exceptions`, `copy_effects`, `last_copy_effect`, `copiable_values`, `copy_source`, `source_chars`, `copiable_exception`
- **`src/chars/layers.rs`** (512 lines): What each modification does in its layer (613.1-613.4), and counters' effects on power, toughness and keywords (122.1a, 613.4c).
  - types: `Find`
  - fns: `pt_reader`, `pt_amounts`, `counters_give_statics`, `apply_keyword_counters`, `apply_counters`, `apply_layer`, `layer_of`, `gains_subtypes`, `own_subtypes`, `reads_pt`, `pt_counter`
- **`src/chars/mod.rs`** (488 lines): Characteristics and the projection (P5; arch: engine.chars.projection, engine.chars.layers).
  - types: `AbilityRef`, `AbilityInst`, `Provenance`, `Chars`, `Subject`, `Legal`, `Projection`, `AbilityCostRule`, `Activation`, `RuleKey`, `EventRule`, `Pass`, `Inst`, `Partial`, `CharsMap`, `Hyp`
  - fns: `printed`, `ident`, `is_keyword`, `is`, `intrinsic_mana`, `has`, `effect`, `mana_source`, `chars`, `chars_as_cast`, `creatures`, `with_projection`, `projection_now`, `chars_or_lki`, `zones_in`
- **`src/chars/project.rs`** (527 lines): Computing the projection (613): the continuous effects instantiated from static abilities and recorded effects, ordered by dependency and timestamp, and applied layer by layer.
  - fns: `statics_of`, `instantiate`, `subjects_env`, `recorded`, `project_hypothetical`, `project`, `project_with`, `project_now`, `depends`
- **`src/chars/rules.rs`** (182 lines): The projection's rule objects other than characteristics: legality (101.2), the counter rules, cost changes of spells (601.2f), event rules, winning and losing.
  - fns: `spells_have`, `counter_rules`, `legal_mods`, `top_and_ascend`, `lands_from_top`, `legal_mods_env`, `cost_change`, `cost_additions`, `cost_change_of`, `cost_delta`, `event_rules`, `cant_lose`, `cant_win`
- **`src/combat.rs`** (252 lines): Combat declarations validated as a whole (arch: engine.turn.attack, engine.turn.blocks; 509.1b–c).
  - types: `Choice`
  - fns: `block_choices`, `subsets`, `choose`, `enumerate`
- **`src/daynight.rs`** (125 lines): Day and night (732), and the daybound and nightbound keywords that change it (702.145).
  - fns: `day_night_events`, `day_night_bound`, `day_night_now`, `transform_barred`, `enters_at_night`, `day_night_check`
- **`src/db.rs`** (1278 lines): The card database and the capability gate (arch: engine.db.gate).
  - types: `CardId`, `DbError`, `LooksBack`, `CardDb`, `Says`
  - fns: `canon`, `has_spend_rule`, `has_library_rule`, `trigger_grows_mana`, `day_night_card`, `back_of`, `can_be_commander`, `color_identity`, `halves_of`, `prepare_of`, `prototype_of`, `bestow_of`, `bestow_base`, `adventure_of`, `nameable`, `is_generated`, `new`, `with_keywords`, `looks_back`, `resolution_recorded`, `ability_resolution_recorded`, `creature_types`, `is_creature_type`, `token_id`, `is_cycling_holder`, `is_keyword_holder`, `holds_keyword_kind`, `blank`, `keyword_holder`, `draw_abilities`, `exile_triggers`, `keyword`, `len`, `is_empty`, `get`, `def`, `find`, `support`, `hash`, `gate`, `unfolded`, `walk`, `programs`, `nested_programs`, `rules`, `program`, `walk_ref`, `unwrap_counters`, `token_defs`, `grows_mana`, `kinds_looked_back_at`, `day_night`, `card`, `token`, `binds`, `expr`, `mana`, `mana_cost`, `verb`, `pattern`, `ability`
- **`src/events/damage.rs`** (99 lines): The results of damage (120.3): the events a damage event adds to its batch.
  - fns: `damage_results`
- **`src/events/mod.rs`** (902 lines): Events: the only way the game changes (arch: engine.events).
  - types: `Position`, `Cause`, `LossReason`, `DamageTarget`, `CopyOrigin`, `CopyExcept`, `Event`, `EventEnv`, `Visibility`, `LogEntry`
  - fns: `of`, `is_discard`, `is_destruction`, `canon`, `token_count`, `visible_to`
- **`src/events/modify.rs`** (455 lines): Applying a replacement to an event: rewriting it, a shield's use (615.7), an `instead` program and the events that join the replaced one's batch (614.1a, 614.5).
  - fns: `replace_first`, `apply_shield`, `enters_attacking`, `join_attack`, `join_replaced`, `additional_effect`
- **`src/events/propose.rs`** (906 lines): The `Propose` frame: one batch of simultaneous events through the replacement step (arch: engine.events.propose, step 1), then applied.
  - types: `Inherit`, `Replaced`, `Pend`, `Wait`, `ProposeFrame`, `Additional`
  - fns: `new`, `mixed`, `additional`, `enter_tapped`, `drop_companions`, `only_this`, `replaces_destruction`, `enters_as_copy`, `copies`, `drop_first`, `propose`, `impossible`, `life_cant_change`, `cant_pay_life`, `sac_forbidden`, `counters_barred`, `entering_counters_barred`, `source_matches`, `draw_watched`, `enter_with_counters`, `end_unentered`, `step_propose`, `handle_propose`, `ask_may`, `token_group`
- **`src/events/replace.rs`** (181 lines): Finding the replacement and prevention rules that apply to a proposed event (614, 615), and the `Forbid` rules that drop it (101.2).
  - fns: `rule_applies`, `protected`, `forbidden`, `replacements`, `matching_replacements`, `pattern_env`, `pattern_env_in`, `affected`
- **`src/frames/attack.rs`** (493 lines): Combat (506–511): declaring attackers and blockers with their restrictions and requirements, and combat damage (510).
  - fns: `attack_candidates`, `cant_attack`, `may_attack`, `attack_cost`, `attack_options`, `pay_to_attack`, `exert_events`, `finish_attackers`, `defending_players`, `attackable`, `defender_of`, `own_blocks`, `attacked_players`, `block_options`, `block_capacity`, `finish_blockers`, `step_damage`, `combat_damage_of`, `controller`, `attack_target`
- **`src/frames/events.rs`** (480 lines): Applying events (arch: engine.events.pipeline): a batch through the state, then what follows it: triggers (603.2), control changes, and the checks that run after every batch.
  - fns: `apply_events`, `apply_events_after`, `controllers`, `after_batch`, `reconfigured`
- **`src/frames/leave.rs`** (110 lines): Leaving the game (800.4): unlike a two-player game, a multiplayer game goes on after a player leaves it (104.5: a player who loses leaves the game).
  - fns: `departing`, `leave_game`, `turn_would_have_begun`
- **`src/frames/mod.rs`** (916 lines): Procedures as frames on the one continuation stack (arch: engine.turn.frames).
  - types: `Frame`, `Mulligan`, `Damage`, `Next`
  - fns: `step_frame`, `handle`, `legal_into`, `playable_lands`, `land_forbidden`, `playable_elsewhere`, `land_back`, `playable_land_backs`, `land_play_left`, `land_check`, `move_to`, `whiles`, `turn_face_up`, `unlock_door`
- **`src/frames/sba.rs`** (239 lines): State-based actions (704) and the end of the game (104).
  - fns: `sba_events`, `check_game_over`, `has_mod`, `legend_violation`
- **`src/frames/start.rs`** (192 lines): Starting the game (103): the first player, opening hands, mulligans (103.5), and cards revealed from the opening hand (103.6).
  - fns: `hand`, `opponents`, `step_start`, `step_opening_hand`, `counted_mulligans`, `step_mulligan`
- **`src/frames/turn.rs`** (408 lines): Turns and steps (500–514): the turn order, each step's turn-based actions, priority, and the cleanup step (514).
  - fns: `step_turns`, `step_turn`, `skips_step`, `step_step`, `kept_mana`, `step_cleanup`
- **`src/game.rs`** (899 lines): The public game API (arch: engine.api.protocol, engine.api.views): sans-I/O, host-driven (P2).
  - types: `Command`, `Replay`, `ReplayError`, `DecisionContext`, `Game`, `CommanderInfo`
  - fns: `setup`, `new`, `run`, `push`, `pending`, `outcome`, `legal`, `respond`, `commands_len`, `concede`, `db`, `players`, `monarch`, `day_night`, `turn_number`, `active_player`, `step`, `life`, `battlefield_len`, `stack_len`, `stack_top`, `library`, `pool`, `mana_units`, `paying`, `payments`, `paying_mana_paid`, `paying_hybrid`, `way_costs`, `decision_context`, `battlefield`, `card_count`, `events`, `debug_frames`, `log`, `unplayable`, `viewer`, `state_hash`, `full_hash`, `replay`, `from_replay`, `state_mut`, `is_background`, `commanders`, `commander_deck`, `enters_with_counters`, `rollback_restores_the_rules_state`
- **`src/ids.rs`** (59 lines): Identifiers.
  - types: `ObjectId`, `PlayerId`, `DecisionId`, `EventId`, `BatchId`, `PlayerSet`
  - fns: `only`, `all`, `with`, `contains`, `canon`
- **`src/interp/exec.rs`** (1300 lines): Running a program (arch: engine.interp.statements): statements one at a time, the questions they ask (choices, payments, new targets 115.7), and the answers; what an action did …
  - fns: `step_program`, `exec`, `ask_attacked`, `token_attacks`, `library_order`, `ask_wait`, `start_pay`, `capture`, `choosable`, `among_ok`, `among_alone`, `name_or_last`, `total_value`, `handle_program`, `retarget_events`, `spell_targets`, `ask_new_target`, `effect_event`, `grant_args_now`
- **`src/interp/expressions/casting.rs`** (51 lines): Expressions (arch: engine.interp.expressions): Casting and payment: the mana spent, the costs paid, kicker.
  - fns: `eval_casting`
- **`src/interp/expressions/characteristics.rs`** (169 lines): Expressions (arch: engine.interp.expressions): Characteristics and counters: power, mana value, colors, types, names, devotion.
  - fns: `eval_characteristics`
- **`src/interp/expressions/history.rs`** (160 lines): Expressions (arch: engine.interp.expressions): History: what happened this turn and this game.
  - fns: `eval_history`
- **`src/interp/expressions/mod.rs`** (338 lines): Evaluating expressions and predicates (arch: engine.interp.expressions): values, object sets, counts, characteristics (projected, or last known information, 608.2h), and …
  - types: `Departed`
  - fns: `vote_matches`, `eval`, `eval_in`, `attachment_legal`, `counters_on`, `player_counters`, `enters_trigger`, `cast_x`, `dealt_this_way_from`, `times_resolved_this_turn`, `stack_data_or_lki`, `power_or_lki`, `controller_or_lki`, `with_departed`, `players_now`, `drop`, `names_of`
- **`src/interp/expressions/objects.rs`** (261 lines): Expressions (arch: engine.interp.expressions): Objects and sets: which objects, whether they exist, how they were, what they are linked to.
  - fns: `eval_objects`
- **`src/interp/expressions/players.rs`** (131 lines): Expressions (arch: engine.interp.expressions): Players: who, their life, whose turn it is.
  - fns: `eval_players`
- **`src/interp/expressions/values.rs`** (165 lines): Expressions (arch: engine.interp.expressions): Values and arithmetic: literals, bindings, numbers, comparisons, connectives.
  - fns: `eval_values`
- **`src/interp/expressions/votes.rs`** (77 lines): Expressions (arch: engine.interp.expressions): Votes and designations: votes, the monarch, the city's blessing, day and night.
  - fns: `eval_votes`
- **`src/interp/mod.rs`** (528 lines): The program interpreter (arch: engine.interpreter): IR v2 run directly, with an explicit continuation (a work stack of blocks, loops and `together` buffers) and an environment …
  - types: `ProgKey`, `Ctx`, `Path`, `Work`, `Wait`, `Capture`, `Acted`, `Prog`, `ProgFrame`
  - fns: `of`, `add`, `new`, `rule`, `with_inherit`, `propose`, `propose_mixed`, `gathered`, `replaced`, `joined`, `prog_of`, `program_of`, `block_at`, `child`, `unwrap_as`, `cmp`, `zone_of`, `target_candidates`, `count_kind`, `def_matches`, `constant`
- **`src/interp/predicates.rs`** (518 lines): Predicates (arch: engine.interp.predicates): whether an object or player matches a `Pred`, now or through a given view of characteristics; and turn-history patterns counted …
  - fns: `matches`, `matches_in`, `count_turn_matches`, `turn_matches`
- **`src/interp/verbs/control.rs`** (94 lines): Verbs (arch: engine.interp.verbs), control and attachment (701.3, 702.95, 724).
  - fns: `verb_control`
- **`src/interp/verbs/counters.rs`** (153 lines): Verbs (arch: engine.interp.verbs), counters (122).
  - fns: `verb_counters`
- **`src/interp/verbs/damage.rs`** (101 lines): Verbs (arch: engine.interp.verbs), damage and life (120, 119, 104).
  - fns: `verb_damage`
- **`src/interp/verbs/designations.rs`** (79 lines): Verbs (arch: engine.interp.verbs), designations and chance: the monarch, the city's blessing, day and night, keyword actions, coins and dice.
  - fns: `verb_designations`
- **`src/interp/verbs/faces.rs`** (221 lines): Verbs (arch: engine.interp.verbs), faces and status: transforming, turning face up or down, phasing, tapping, preparing, doors.
  - fns: `verb_faces`
- **`src/interp/verbs/mana.rs`** (144 lines): Verbs (arch: engine.interp.verbs), mana (106).
  - fns: `verb_mana`
- **`src/interp/verbs/mod.rs`** (340 lines): The verbs (701 keyword actions and the rest): what each does, as events proposed to the replacement and prevention rules (614, 615) before they happen.
  - fns: `turn_down_to_enter`, `verb`, `verb_events`, `land_faces`, `play_land`, `cast_free`, `face_name`, `tapped_for`
- **`src/interp/verbs/stack.rs`** (155 lines): Verbs (arch: engine.interp.verbs), the stack: countering, retargeting, casting and playing (601, 701.6, 115.7).
  - fns: `verb_stack`
- **`src/interp/verbs/tokens.rs`** (144 lines): Verbs (arch: engine.interp.verbs), tokens and copies (111, 707).
  - fns: `verb_tokens`
- **`src/interp/verbs/turn.rs`** (71 lines): Verbs (arch: engine.interp.verbs), turns, phases and combat (500, 506).
  - fns: `verb_turn`
- **`src/interp/verbs/zones.rs`** (324 lines): Verbs (arch: engine.interp.verbs), zones: moving objects, and what an entering permanent is given (400, 614.1c).
  - fns: `verb_zones`
- **`src/invariants.rs`** (419 lines): Runtime invariants (master plan, step 6; `docs/reports/2026-12-02-step-6-invariants.md`).
  - types: `Violation`, `Why`, `Batch`
  - fns: `fmt`, `violation`, `set_checked`, `checked`, `take_capture_flags`, `check_invariants`, `after_action`, `fail`, `sba_pass`, `sba_done`, `check_targets_dropped`, `check_players`, `check_turn_start`, `check_combat`, `check_priority`, `check_sba_conditions`, `check_attachments`
- **`src/lib.rs`** (51 lines): The rules kernel (`docs/architecture/engine/`).
- **`src/patterns.rs`** (615 lines): Event patterns (arch: engine.triggers.patterns): whether an event matches a pattern, binding the pattern's names.
  - types: `View`
  - fns: `zone_in_set`, `pattern_matches`
- **`src/protocol.rs`** (290 lines): The decision protocol (arch: engine.api.protocol): one pending decision at a time, a small closed set of kinds, atomic choices (combinatorial choices are sequences of small ones).
  - types: `TriggerOrigin`, `Reason`, `TargetChoice`, `ManaAbility`, `DeclareKind`, `DecisionKind`, `Pending`, `Response`, `Outcome`, `RulesError`, `Audience`
- **`src/setup.rs`** (172 lines): Game setup and limits (arch: engine.api.setup, engine.api.limits).
  - types: `Limit`, `Limits`, `PlayerSetup`, `AttackOption`, `Options`, `CommanderOptions`, `Setup`, `SetupError`
  - fns: `default`, `deck`, `canon`
- **`src/state/access.rs`** (864 lines): Reading the state: zones, objects, players, the stack, last known information (608.2h), and scopes (a batch's changes, committed or rolled back as one).
  - fns: `new`, `all_objects`, `object`, `players`, `player`, `battlefield`, `exile`, `command`, `stack`, `controlled_by`, `delayed`, `take_combat_skip`, `sba_checked`, `take_added_phases`, `added_phase`, `set_added_phase`, `ending_turn`, `phased`, `phased_out`, `phased_with`, `links`, `encoded_on`, `stack_data`, `effects`, `triggers`, `hop`, `successor`, `card_of`, `modes_chosen`, `permission_used`, `memory`, `pairs`, `mana_spent`, `mana_spent_from`, `paid_optional`, `times_paid`, `paid_with`, `used_to_craft`, `cast_via`, `cast_under`, `saddled`, `designation`, `designations_of`, `foretold`, `warped`, `plotted`, `summoning_sick`, `came_under_control_since_last_upkeep`, `enters_transformed`, `saddlers`, `unlocked`, `prepared`, `prepare_copy_of`, `loyalty_used`, `activated_this_turn`, `damaged_object_this_turn`, `dealt_damage`, `damaged_this_turn`, `drawn_this_turn`, `triggered_this_turn`, `remember_lki`, `remember_entered`, `witness`, `witnesses`, `witnessed`, `entered_as`, `lki`, `ignores`, `turn_number`, `commander_of`, `commanders_of`, `commander_casts_by`, `commander_casts`, `commander_cards`, `commander_casts_of`, `commander_damage`, `commander_returns`, `setup_commander`, `setup_life`, `on_adventure`, `take_extra_turn`, `regular_turn`, `set_regular_turn`, `blessed`, `cost_opponent`, `monarch`, `day_night`, `active`, `step`, `starting_player`, `chooser`, `combat`, `in_combat_phase`, `outcome`, `log`, `limits`, `object_count`, `card_count`, `turn_order_from`, `new_batch`, `new_lineage`, `envelope`, `setup_counters`, `setup_card`, `timestamp`, `in_scope`, `open_scope`, `commit_scope`, `rollback_scope`
- **`src/state/apply/combat.rs`** (61 lines): Applying events: Combat: attackers, blockers, the combat damage step.
  - fns: `apply_combat`
- **`src/state/apply/control.rs`** (72 lines): Applying events: Control and attachment, pairing.
  - fns: `apply_control`
- **`src/state/apply/counters.rs`** (72 lines): Applying events: Counters on objects and players.
  - fns: `apply_counters`
- **`src/state/apply/damage.rs`** (73 lines): Applying events: Damage and life.
  - fns: `apply_damage`
- **`src/state/apply/designations.rs`** (89 lines): Applying events: Designations and records: plotted, foretold, encoded, linked, remembered, the monarch.
  - fns: `apply_designations`
- **`src/state/apply/effects.rs`** (133 lines): Applying events: Effects and triggers: continuous effects, shields, triggered and delayed abilities.
  - fns: `apply_effects`
- **`src/state/apply/faces.rs`** (145 lines): Applying events: Status and faces: tapped and untapped, face down and up, transforming, prepared, Rooms, Adventures, bestow, prototype.
  - fns: `apply_faces`
- **`src/state/apply/game.rs`** (47 lines): Applying events: The game: its start and end, random results, records with no state.
  - fns: `apply_game`
- **`src/state/apply/mana.rs`** (44 lines): Applying events: Mana: adding, spending, emptying pools.
  - fns: `apply_mana`
- **`src/state/apply/mod.rs`** (398 lines): Applying one event to the state (arch: engine.events.writer: every write is an event): every event kind's effect on objects, zones, players and the stack, within the limits (a …
  - types: `Applied`
  - fns: `without_card`, `count_batch`, `remove_from_combat`, `apply`, `end_on_limit`, `object_mut`, `stack_data_mut`, `relocate`
- **`src/state/apply/stack.rs`** (179 lines): Applying events: The stack: abilities and spells, targets, choices made while casting.
  - fns: `apply_stack`
- **`src/state/apply/tokens.rs`** (188 lines): Applying events: Tokens, emblems and copies of cards.
  - fns: `apply_tokens`
- **`src/state/apply/turn.rs`** (89 lines): Applying events: Turns, phases and steps.
  - fns: `apply_turn`
- **`src/state/apply/zones.rs`** (280 lines): Applying events: Zones: moves, draws, shuffles, phasing, leaving the game.
  - fns: `apply_zones`
- **`src/state/check.rs`** (412 lines): The runtime invariants that read the state's own fields (step 6; `crate::invariants`): zones and cards (invariant 1), player references (3), follows (4), and checked mode's …
  - types: `Checks`, `SbaPass`
  - fns: `seal_setup`, `set_checked`, `checked`, `found`, `take_found`, `take_capture_flags`, `new_turn_seen`, `sba_pass`, `sba_reset`, `tokens_elsewhere`, `follow`, `batch_of`, `move_batch`, `follow_hop`, `verify_entering`, `note_capture`, `verify_follow`, `check_zones`, `check_player_refs`
- **`src/state/encode.rs`** (695 lines): The canonical encoding of the state (P3, P4): what the state hash and snapshots are computed from; every field that matters is in it, in a fixed order.
  - fns: `encode`, `object`, `stack_data`, `spent_from_canon`
- **`src/state/mod.rs`** (694 lines): Base game state (arch: engine.state-and-events) and its only writer, [`State::apply`] (P6).
  - types: `Zone`, `DayNight`, `Step`, `Object`, `StackData`, `FaceDown`, `PendingTrigger`, `DelayedTrigger`, `RecordedEffect`, `CopySource`, `Restriction`, `ManaSource`, `ManaUnit`, `Lki`, `Player`, `Combat`, `Core`, `Witness`, `State`
  - fns: `canon`, `is_public`, `starts_phase`, `is_main`, `name`, `ward`, `by_mana_cost`, `entering`, `code`, `event_object`, `pool`
- **`src/stats.rs`** (41 lines): Work counters for instrumentation: how often the expensive operations run.
  - types: `Counter`
  - fns: `new`, `bump`, `get`, `default`, `snapshot`
- **`src/subtypes.rs`** (222 lines): Subtype sets (205.3), generated from `docs/cr/cr.txt` (CR effective Nov 6, 2026) by the list in each rule; `subtype_sets_match_the_cr` (tcg-harness) checks them against the CR.
  - types: `SubtypeSet`
  - fns: `normalized`, `correlated`, `set_of`
- **`src/triggers/collect.rs`** (710 lines): Collecting triggered abilities after a batch (603.2, 603.10): each event against the listeners, looking back for leaves-the-battlefield events (603.10a), with the trigger …
  - types: `Before`, `Seen`
  - fns: `did_once`, `looks_back`, `from_anywhere`, `looked_back_at`, `monarch_draw`, `monarch_steal`, `kernel_only`, `seen`, `before_batch`, `before_control_change`, `match_triggers`, `trigger_times`, `put_by`, `chapter_crossed`, `chapters`, `once_ok`, `did_once_this_turn`
- **`src/triggers/history.rs`** (105 lines): The turn history (608.2i): what each event was about, as it happened.
  - fns: `history_kind`, `history_objects`, `remember_history`
- **`src/triggers/listen.rs`** (198 lines): The listeners: the triggered abilities of the projected abilities of objects (603.2), and state triggers (603.8).
  - types: `Listener`
  - fns: `listeners`, `listeners_among`, `state_triggers`, `state_triggers_among`, `state_trigger_times`
- **`src/triggers/matching.rs`** (262 lines): A trigger's event pattern against an event that happened (603.2): its `:when`, and what the shared matcher (`crate::patterns`) reads for triggers: keyword actions, the zone a …
  - types: `ActionEvent`
  - fns: `irradiated`, `paired_with`, `paired_with_by`, `first_in_draw_step`, `cast_zone`, `action_event`, `trigger_matches`, `nth_of_turn`, `event_amount`
- **`src/triggers/mod.rs`** (284 lines): Triggered abilities (arch: engine.triggers.model; 603).
  - fns: `triggerable`, `every_triggerable_kind_can_match`
- **`src/triggers/stack.rs`** (85 lines): Putting pending triggered abilities on the stack (603.3): APNAP order, each player ordering their own (603.3b).
  - fns: `step_name`, `next_triggers`, `step_triggers`, `put_trigger`, `choose_trigger_event`, `drop_trigger`
- **`src/value.rs`** (179 lines): Runtime values of program bindings (arch: language.ir.bindings).
  - types: `Value`
  - fns: `objects`, `players`, `int`, `truthy`, `canon`, `canon_target`
- **`src/view.rs`** (172 lines): Per-audience views (P8, arch: engine.api.views): what an audience may know, and nothing more.
  - types: `ObjectView`, `PlayerView`, `View`
  - fns: `view`

### tcg-lang

- **`src/compile/abilities.rs`** (688 lines): Abilities (arch: language.ir.families) and static rules (arch: language.ir.families): a card's abilities, their parameters, and the rules a static ability makes.
  - types: `PatternUse`
  - fns: `ability_with`, `ability_params`, `ability_captures`, `ability_body`, `craft`, `is_this`, `pattern_used`
- **`src/compile/costs.rs`** (312 lines): Cost parts (118, arch: language.ir.families): `(cost …)` and its parts, mana costs.
  - fns: `mana`, `constant_cost`, `cost`
- **`src/compile/expressions/casting.rs`** (72 lines): Expressions (arch: language.ir.families): Casting and payment: the mana spent, the costs paid, kicker.
  - fns: `expr_casting`
- **`src/compile/expressions/characteristics.rs`** (82 lines): Expressions (arch: language.ir.families): Characteristics and counters: power, mana value, colors, types, names, devotion.
  - fns: `expr_characteristics`
- **`src/compile/expressions/history.rs`** (106 lines): Expressions (arch: language.ir.families): History: what happened this turn and this game.
  - fns: `expr_history`
- **`src/compile/expressions/mod.rs`** (152 lines): Expressions (arch: language.ir.families): Atoms.
  - types: `Subfamily`
  - fns: `expr`, `selector_call`, `vote_named`, `step_named`
- **`src/compile/expressions/objects.rs`** (228 lines): Expressions (arch: language.ir.families): Objects and sets: which objects, whether they exist, how they were, what they are linked to.
  - fns: `expr_objects`
- **`src/compile/expressions/players.rs`** (152 lines): Expressions (arch: language.ir.families): Players: who, their life, whose turn it is.
  - fns: `expr_players`
- **`src/compile/expressions/values.rs`** (110 lines): Expressions (arch: language.ir.families): Values and arithmetic: literals, bindings, numbers, comparisons, connectives.
  - fns: `expr_values`
- **`src/compile/expressions/votes.rs`** (86 lines): Expressions (arch: language.ir.families): Votes and designations: votes, the monarch, the city's blessing, day and night.
  - fns: `expr_votes`
- **`src/compile/mod.rs`** (1244 lines): Forms → IR v2 (arch: language.ir.card-file, language.ir.families), with prelude expansion and static checks (arch: language.compiler.checks): types, binding scope, totality (no …
  - types: `Error`, `Macro`, `Prelude`, `KeywordForm`, `Ty`, `Cx`, `Blank`, `Named`, `Finds`
  - fns: `body_after`, `option_takes_value`, `shape_options`, `err`, `name`, `keyword_arg`, `counter_kind_supported`, `new`, `bind`, `bind_name`, `lookup`, `mark_read`, `was_read`, `unread`, `scoped`, `enter`, `list`, `atom`, `get`, `contains_key`, `mark`, `all_read`, `finish`, `args`, `desugar_chapters`, `desugar_levels`, `desugar_backup`, `compile_card`, `mentions_x`, `x_is_set`, `unset`, `compile_card_inner`
- **`src/compile/modifications/abilities.rs`** (124 lines): Modifications (arch: language.ir.families): Abilities: layer 6 (613.1f).
  - fns: `modification_abilities`
- **`src/compile/modifications/combat.rs`** (152 lines): Modifications (arch: language.ir.families): Combat rules: attacking and blocking (508, 509).
  - fns: `modification_combat`
- **`src/compile/modifications/copy.rs`** (77 lines): Modifications (arch: language.ir.families): Copy and control: layers 1 and 2 (613.1a-b).
  - fns: `modification_copy`
- **`src/compile/modifications/mod.rs`** (117 lines): Modifications (arch: language.ir.families): what a continuous effect does to the objects it affects, and colors.
  - types: `Subfamily`
  - fns: `colors`, `modification`
- **`src/compile/modifications/permissions.rs`** (255 lines): Modifications (arch: language.ir.families): Rules on objects: casting, costs, protection and what can be done to them.
  - fns: `modification_permissions`
- **`src/compile/modifications/players.rs`** (272 lines): Modifications (arch: language.ir.families): Rules on players.
  - fns: `modification_players`
- **`src/compile/modifications/pt.rs`** (34 lines): Modifications (arch: language.ir.families): Power and toughness: layer 7 (613.4).
  - fns: `modification_pt`
- **`src/compile/modifications/types.rs`** (70 lines): Modifications (arch: language.ir.families): Types and colors: layers 4 and 5 (613.1d-e).
  - fns: `modification_types`
- **`src/compile/patterns.rs`** (831 lines): Event patterns (arch: language.ir.families): what a triggered ability, a replacement or a count of events looks for.
  - fns: `head_is`, `pattern`
- **`src/compile/predicates.rs`** (428 lines): Predicates (arch: language.ir.families): conditions on objects and players.
  - fns: `zoned`, `has_pred`, `cmp`, `pred_opt`, `pred`, `source_pred`, `ok`
- **`src/compile/prelude.rs`** (323 lines): The prelude (arch: language.prelude): macros (defverb, defselector, defkeyword), their expansion with hygiene, and the checks on them (no cycles, known parameters).
  - fns: `parse`, `keywords`, `version`, `is_keyword`, `keyword_params`, `keyword_cost_activated_only`, `check_acyclic`, `unmentioned`, `mentions`, `expand`, `binders`, `subst`
- **`src/compile/rules.rs`** (587 lines): Rules of a static ability or an effect (arch: language.ir.families): `affect`, `replace`, `prevent`, cost changes and the rest.
  - fns: `spells_have_rules`, `rule`, `cause_checked`
- **`src/compile/signature.rs`** (478 lines): Forms checked against their documented shape (toolchain step 1, `docs/archive/ROADMAP-to-2026-12-01.md`).
  - types: `Takes`, `Signature`, `Tok`, `Node`
  - fns: `tokens`, `seq`, `count`, `parse`, `binds_name`, `table`, `canon`, `nearest`, `dist`, `shape`, `has`, `check`, `check_against`, `shapes_parse`, `binders_are_derived`, `every_signature_parses`
- **`src/compile/signatures.rs`** (678 lines)
- **`src/compile/statements/bindings.rs`** (101 lines): Statements (arch: language.ir.bindings): Bindings: naming results and values.
  - fns: `stmt_bindings`
- **`src/compile/statements/choices.rs`** (473 lines): Statements (arch: language.ir.program): Choices: players choose objects, modes, numbers, colors, names.
  - fns: `stmt_choices`
- **`src/compile/statements/control.rs`** (116 lines): Statements (arch: language.ir.program): Control flow: optional actions, conditions, repetition, simultaneous actions, payments.
  - fns: `stmt_control`
- **`src/compile/statements/effects.rs`** (204 lines): Statements (arch: language.ir.program): Effects and later abilities: continuous effects, delayed and reflexive triggers.
  - fns: `stmt_effects`
- **`src/compile/statements/mod.rs`** (629 lines): Programs (arch: language.ir.program) and costs (arch: language.ir.families): blocks, statements, targets, and the forms that nest them.
  - types: `Subfamily`
  - fns: `program`, `target_form`, `program_in`, `block`, `nested`, `expect`, `pays`, `stmt`, `each_may`, `vote`, `named_expr`, `zone`, `total_option`, `among_options`
- **`src/compile/verbs/control.rs`** (31 lines): Verbs (arch: language.ir.families): Control and attachment (701.3, 702.95, 724).
  - fns: `verb_control`
- **`src/compile/verbs/counters.rs`** (89 lines): Verbs (arch: language.ir.families): Counters (122).
  - fns: `verb_counters`
- **`src/compile/verbs/damage.rs`** (38 lines): Verbs (arch: language.ir.families): Damage and life (120, 119, 104).
  - fns: `verb_damage`
- **`src/compile/verbs/designations.rs`** (75 lines): Verbs (arch: language.ir.families): Designations and chance: the monarch, the city's blessing, day and night, keyword actions, coins and dice.
  - fns: `verb_designations`
- **`src/compile/verbs/faces.rs`** (48 lines): Verbs (arch: language.ir.families): Faces and status: transforming, turning face up or down, phasing, tapping, preparing, doors.
  - fns: `verb_faces`
- **`src/compile/verbs/mana.rs`** (201 lines): Verbs (arch: language.ir.families): Mana (106).
  - fns: `verb_mana`
- **`src/compile/verbs/mod.rs`** (139 lines): The verbs (arch: language.ir.program): each verb form and its options, one file per subfamily (the headings of the language reference); here the dispatcher and what the …
  - types: `Subfamily`
  - fns: `attacks_opt`, `as_spell_opt`, `entering_as`, `listed`, `verb`
- **`src/compile/verbs/stack.rs`** (45 lines): Verbs (arch: language.ir.families): The stack: countering, retargeting, casting and playing (601, 701.6, 115.7).
  - fns: `verb_stack`
- **`src/compile/verbs/tokens.rs`** (161 lines): Verbs (arch: language.ir.families): Tokens and copies (111, 707).
  - fns: `verb_tokens`
- **`src/compile/verbs/turn.rs`** (55 lines): Verbs (arch: language.ir.families): Turns, phases and combat (500, 506).
  - fns: `verb_turn`
- **`src/compile/verbs/zones.rs`** (237 lines): Verbs (arch: language.ir.families): Zones: moving objects, and what an entering permanent is given (400, 614.1c).
  - fns: `verb_zones`
- **`src/format.rs`** (329 lines): The card language's formatter (toolchain step 5, `docs/archive/ROADMAP-to-2026-12-01.md`): one canonical layout for `.card`, `.sx` and the prelude, so that diffs show changes …
  - types: `Printer`
  - fns: `key`, `is_option`, `has_value`, `text`, `blank`, `led`, `start`, `flat`, `comments`, `lead`, `form`, `format`
- **`src/lib.rs`** (66 lines): The card language (arch: language.ir-and-compiler): S-expression surface → IR v2.
  - types: `Percent`
  - fns: `load_prelude`, `compile_source`, `has_renamed_word`, `line_col`
- **`src/reader.rs`** (288 lines): S-expression reader (arch: language.compiler.organization): text → generic tree with byte spans.
  - types: `Span`, `Sx`, `ReadError`, `Comment`, `Owner`
  - fns: `span`, `atom`, `list`, `head`, `fmt`, `read`, `read_with_comments`, `attach`, `starting_at`, `closing`, `read_inner`, `reads_forms_atoms_strings_mana`, `comments_lead_the_form_after_them`, `errors_have_spans`

### tcg-lsp

- **`src/forms.rs`** (677 lines)
- **`src/lib.rs`** (749 lines): A language server for the card language (toolchain step 4, `docs/archive/ROADMAP-to-2026-12-01.md`): `.card` cards and the prelude, `.sx` scenarios.
  - types: `Loc`, `Sentence`, `Index`, `Server`, `Form`, `Named`
  - fns: `position`, `offset`, `range`, `range_json`, `words`, `without_reminder`, `path_of`, `uri_of`, `loc_json`, `at_cursor`, `forms_named`, `named`, `new`, `root`, `set_root`, `fresh_prelude`, `index`, `text`, `diagnostics`, `hover`, `definition`, `references`, `completion`, `document_symbols`, `workspace_symbols`, `handle`
- **`src/main.rs`** (123 lines): `tcg-lsp`: the card language server over stdio (JSON-RPC with `Content-Length` framing).
  - fns: `modified`, `main`, `reexec`

### tcg-play

- **`src/auto.rs`** (1168 lines): Playing for the player: auto-pass (stopping where a player would want to act), auto-pay (lands before creatures, colors first; it stops when it doesn't know), and the random agent.
  - types: `PayState`, `Plan`, `ProbeAt`, `Probed`, `Planner`, `Counters`, `Produces`, `Shortfall`
  - fns: `auto`, `pass_until`, `marks`, `auto_pay`, `agent_moves`, `put_there_by`, `auto_pay_step`, `auto_castable_within`, `auto_uses`, `plan_payment_within`, `position`, `probe_at`, `solve`, `moves`, `probed`, `produces`, `players`, `known_at`, `side_effects`, `probe`, `probe_rest`, `only_life_left`, `paid`, `shortfall`, `pay_pick_with`
- **`src/auto_audit.rs`** (937 lines): Auto-pay, tested; and a diagnostic: for every spell offered at priority in random games, start it on a copy, answer its choices, and let auto-pay pay.
  - types: `End`, `Counts`
  - fns: `auto_pays`, `auto_pays_against`, `auto_pay_finds_the_way_that_pays`, `auto_pay_spends_restricted_mana`, `restricted_mana_made_while_paying`, `auto_pay_leaves_sources_with_a_price_to_the_player`, `auto_pay_chooses_nykthos_color_by_what_it_makes`, `review_scenario`, `auto_paid`, `castable`, `a_phyrexian_symbol_taps_only_what_pays`, `a_hybrid_cost_with_a_choice_left_is_paid`, `a_filter_makes_its_own_mana_only`, `a_filter_with_a_price_is_the_players`, `a_dual_land_is_kept_for_later`, `nyx_lotus_is_used`, `a_colorless_symbol_isnt_paid_by_a_color`, `snow_mana_pays_snow_symbols`, `a_filters_fixed_mixed_mana_is_its_units`, `mana_in_a_branch_is_the_branch_taken`, `fixed_mixed_mana_is_its_units`, `a_filter_nets_what_it_makes_less_its_cost`, `snow_symbols_are_matched_whatever_the_order`, `a_source_is_judged_where_it_pays`, `auto_pay_taps_exotic_orchard_for_the_color_needed`, `auto_pay_counts_restricted_mana_the_spell_can_spend`, `a_cost_the_free_sources_cant_cover_is_given_up_at_once`, `a_filter_choosing_its_color_is_probed_by_color`, `kind`, `at_priority`, `payable`, `try_cast`, `auto_audit`, `auto_pay_pays_what_it_can`, `audit`
- **`src/labels.rs`** (666 lines): Wording: every option, decision, cost and amount of mana as the page shows it.
  - fns: `option_meta`, `obj_name`, `name_now`, `playable_name`, `name`, `target`, `mode_info`, `trigger_text`, `modes_of`, `ability_text`, `oracle_line`, `label`, `kind_text`, `unplayable_text`, `mana_text`, `part_text`, `cost_text`, `token_key`, `purpose_verb`, `capitalized`
- **`src/lib.rs`** (581 lines): A play session for the simulator (`web/`): one human plays both players through the public protocol, following the rules like any host would.
  - types: `Pool`, `DeckList`, `Node`, `Session`
  - fns: `from_bundle`, `playable`, `find`, `parse_deck`, `deck_text`, `plural`, `fold_names`, `esc`, `oid`, `new`, `command`, `hash_json`, `game`, `digits`, `g_snapshot`, `cmd_view`, `bundle`
- **`src/log.rs`** (661 lines): The game log: each event as a sentence, with its rule and the objects it concerns.
  - fns: `event_text`, `log_lines`, `recent`
- **`src/play.rs`** (273 lines): A game in the session: starting one, answering, and the history tree (undo, redo, jumping to any earlier decision).
  - fns: `random_deck`, `random_commander_deck`, `new_game`, `start`, `respond`, `apply`, `jump`, `undo`, `redo`, `path_json`, `tree_json`, `remember_names`
- **`src/replay.rs`** (56 lines): Replay files: the deck lists, the seed and every answer; loading one reproduces the game exactly.
  - fns: `replay_text`, `load_replay`
- **`src/trace.rs`** (73 lines): Instrumentation: with `TCG_TRACE=1`, a watcher thread prints every second which work counters grew (the kernel's and the session's) and what the session is doing, so a slow or …
  - fns: `enabled`, `doing`, `snapshot`, `watch`
- **`src/view.rs`** (839 lines): The state the page renders (JSON): players, zones, objects, cards, the pending decision and its options, the debug view.
  - fns: `pool_json`, `debug_json`, `inspect`, `obj_json`, `frame_json`, `on_table`, `select_json`, `about_on_table`, `frame_context`, `frame_body`, `pick_prompt`, `card_json`, `kinds_json`, `commander_name`, `state`

### fragarach

- **`src/Core/Core.hs`** (330 lines): The core language: a card as a small program.
  - types: `Var`, `Term`, `Range`, `Target`, `Form`, `Ability_`, `Mode`, `Ability`, `Stmt`, `Names`
  - fns: `rangeOf`, `walk`, `mapTerms`, `mapStmts`, `stmtTerms`, `replace`, `subterms`, `formWith`, `allTargets`, `overAbility`, `label`, `outOfScope`, `outOfScopeEach`, `impossible`, `naming`, `face`, `indent`, `ability`, `target`, `named`, `range`, `stmt`, `term`
- **`src/Core/Elab.hs`** (965 lines): From the parsed sentences of an ability to one program in the core language.
  - types: `Ctx`, `Env`, `St`, `Elab`
  - fns: `runElab`, `gap`, `usedBy`, `app0`, `one`, `exactly`, `conj`, `meaning`, `denote`, `hostOf`, `reference`, `transparent`, `postfix`, `term`, `inner`, `kind`, `raw`, `deedTerm`, `mana`, `low`, `declare`, `pick`, `quoted`, `flush`, `statement`, `lastStep`, `patch`, `patchWhere`, `clause`, `changed`, `exceptions`, `action`, `deed`, `several`, `castsThis`, `sentences`, `follow`, `settle`, `onTerms`, `change`, `x_`, `has`, `stmtHas`, `stmtHasHead`, `inside`, `costs`, `unitAbility`
- **`src/Core/Face.hs`** (90 lines): One face of a card: its units, joined into abilities of the core language.
  - types: `Row`
  - fns: `split`, `row`, `cards`, `ruled`, `compileFace`, `faceAbilities`
- **`src/Engine.hs`** (204 lines): Programs of the core language written in the engine's card language (S-expressions).
  - fns: `tidy`, `convert`, `convertTagged`, `printedFace`, `plainNames`, `heads_`, `termsOf`, `mapAbility`
- **`src/Engine/Base.hs`** (104 lines): The backend's common ground: the headers file, the S-expressions it writes and their layout, a refusal, and the state `E` of the writer.
  - types: `Header`, `Sx`, `C`, `E`
  - fns: `headers`, `render`, `no`, `headOf`, `used`, `name`, `ref`, `put`, `you_`, `number_`
- **`src/Engine/Cost.hs`** (104 lines): Costs.
  - fns: `mana`, `cost`, `exactly`, `energy`, `phrase`, `clue`, `kindOf`
- **`src/Engine/Keyword.hs`** (54 lines): Keywords.
  - fns: `keyword`, `protection`
- **`src/Engine/Statement.hs`** (656 lines): Granted abilities, lasting changes and durations, statements, abilities and static abilities: one recursive group (an ability holds statements, which grant abilities).
  - fns: `granted`, `changes`, `duration`, `block`, `run`, `stmt_`, `alone`, `eachAlone`, `zoneOfKind`, `chosen`, `target_`, `act`, `ability_`, `roman`, `splitOn`, `static`
- **`src/Engine/Term.hs`** (526 lines): Objects and players, predicates, numbers and conditions, events: one recursive group (an object is described by predicates, which count objects and name events).
  - types: `T`
  - fns: `object`, `said`, `manifold`, `playerish`, `players`, `moving`, `conjuncts`, `set`, `atom`, `lower`, `word`, `colour`, `pred1`, `neg`, `quote`, `stat`, `bound`, `counter`, `number`, `thereBe`, `condition`, `event`, `step`
- **`src/IR/IR.hs`** (277 lines): The typed IR.
  - types: `Name`, `Hole`, `Sort`, `Place`, `At`, `Object`, `Thing`, `Player`, `Recipient`, `Kind`, `Status`, `Trait`, `Choosable`, `Done`, `Range`, `Number`, `Stat`, `Order`, `CounterKind`, `Zone`, `Entering`, `Phase`, `Whose`, `Window`, `Duration`, `Happening`, `Meeting`, `Damage`, `Event`, `State`, `Condition`, `Keyword`, `KeywordArg`, `Mana`, `ManaMade`, `Token`, `Deed`, `Handling`, `Dealing`, `Act`, `Doing`, `Standing`, `Fact`, `Among`, `Flag`, `Change`, `Target`, `Stmt`, `Subject`, `Limit`, `Form`, `Ability`
- **`src/IR/Invertible.hs`** (243 lines): Descriptions that run both ways: from a core term to the typed IR, checking sorts and places on the way, and back.
  - types: `Places`, `Env`, `Stop`, `Check`, `Args`, `Form_`
  - fns: `bind`, `unknown`, `as`, `nil`, `term1`, `shape`, `exactly`, `ref`, `text`, `ordinal`, `inside`, `list`, `opt`, `optList`, `conj`, `only`, `wordOf`, `called`, `enum`, `word`, `is`, `each`, `verbs`, `plainly`, `after`, `sort_`, `sortOf`, `sortIn`, `playerWord`, `theOne`, `kindSort`, `placeOf`, `count`, `goes`, `still`
- **`src/IR/IrCheck.hs`** (21 lines): The check of an IR file's card: every ability has a full typed IR, and every name is defined once, before it is used.
  - fns: `check`
- **`src/IR/Prism.hs`** (31 lines): A constructor as a partial isomorphism (Rendel and Ostermann, "Invertible syntax descriptions"): it can be built from its fields, and matched to give them back.
  - types: `Prism`
  - fns: `prisms`
- **`src/IR/Sexp.hs`** (365 lines): The typed IR as text, for other software: S-expressions, written and read.
  - types: `Sx`, `Read_`, `Entry`
  - fns: `layout`, `flat`, `word`, `bare`, `spoken`, `aliases`, `unaliases`, `isName`, `write`, `writeCard`, `list`, `ability`, `target`, `name`, `range`, `stmt`, `term`, `readCards`, `bad`, `parse`, `card_`, `apart`, `fresh`, `text`, `var`, `ability_`, `heads`, `part`, `target_`, `range_`, `stmt_`, `plainWord`, `term_`
- **`src/IR/Typed.hs`** (565 lines): Between the core language and the typed IR, described once for both directions.
  - fns: `placeAt`, `object`, `checked`, `permanent`, `past`, `objects`, `someOf`, `everyOf`, `named`, `thing`, `player`, `players`, `single`, `recipient`, `range`, `rangeBack`, `number`, `counter`, `counted`, `counted_`, `countedOn`, `perEach`, `size_`, `kind`, `doneThen`, `zone`, `entering`, `window`, `duration`, `event`, `departed`, `condition`, `keyword`, `grammarKeywords`, `lexical`, `mana`, `made`, `token`, `act`, `exceptions`, `choosable`, `given`, `change`, `fact`, `among`, `target`, `block`, `maybe_`, `one_`, `stmt`, `subject`, `limits_`, `ability`, `typed`, `plain`
- **`src/IR/Wording.hs`** (261 lines): Wording that the typed IR does not hold.
  - fns: `parts`, `norm`, `unlet`, `target`, `range`, `block`, `stmt`, `theHost`, `w0`, `go`, `rule`, `wordings`, `others`
- **`src/IR/Wrongs.hs`** (27 lines): Programs with one thing in the wrong place, shared by `types` (which prints what the checker says of each) and the test suite (which fails if one is accepted).
  - fns: `wrongs`
- **`src/Refs/Refs.hs`** (424 lines): Binds the reference leaves of parsed trees (It, They, ThatOne, ThatPlayer, ...) to something said before.
  - types: `Outcome`, `Result`, `Sort`, `Said`, `Role`, `Item`
  - fns: `candidates`, `cause`, `refer`, `seeing`, `fun`, `condition`, `notMade`, `permanent`, `ways`, `items`, `deeds`, `linked`, `own`, `names`, `fits`, `resolve`, `resolveIn`
- **`src/Say/Back.hs`** (686 lines): Exploration: from a program in canonical form back to trees of the grammar, and so to English.
  - types: `E`, `Cat`, `Grammar`, `St`, `G`
  - fns: `showE`, `grammar`, `low`, `conj`, `app0`, `one`, `oneOf`, `say`, `with_`, `phrase`, `learn`, `learns`, `spoken`, `acting`, `deed`, `without`, `quoted`, `property`, `flat`, `offer`, `step`, `action`, `wholeAction`, `whole`, `sentence`, `sentenceAsIs`, `aimed`, `clause`, `units`, `trigger`, `sentences`, `restrictions`, `costs`, `linesOf`, `backAll`, `back`
- **`src/Say/Mutate.hs`** (128 lines): Programs the corpus does not contain, made from the ones it does: a subterm of one ability is put in a slot of another.
  - types: `Slot`, `Slot'`, `Cell`
  - fns: `headOf`, `closed`, `slots`, `deep'`, `at`, `list`, `range`, `target`, `stmts`, `stmt`, `sorts`, `cellsOf`, `stable`
- **`src/Say/Par.hs`** (29 lines): Evaluate independent pure results on every core (GHC's threaded runtime, +RTS -N).
  - fns: `forceAll`
- **`src/Text/Tree.hs`** (27 lines): Parsed trees whose nodes know their place.
  - types: `Path`, `Tree`
  - fns: `tree`, `shown`, `nodes`
- **`app/Census.hs`** (49 lines): Exploration: every use of a word in the complete core programs: card, the place it stands in, the word and its arity.
  - fns: `terms`, `rng`, `tgt`, `ofAbility`, `uses`, `main`
- **`app/Compile.hs`** (37 lines): Reads build/cards_*.tsv on stdin: one line per unit with its card, face, type line, ability, kind, label, tree and text.
  - fns: `main`
- **`app/Convert.hs`** (54 lines): Writes compiled cards in the engine's card language.
  - fns: `main`, `canonical`
- **`app/IrFile.hs`** (131 lines): The typed IR as files.
  - fns: `main`, `toEngine`, `split`, `readOne`, `readAll`, `law`
- **`app/Main.hs`** (31 lines): The one fragarach binary: `fragarach COMMAND ARGS...`.
  - fns: `commands`, `main`
- **`app/Passes.hs`** (63 lines): Pipeline proof: read trees parsed by GF, convert them to the exported Haskell types, run a trivial pass, and check that converting back gives the same tree.
  - fns: `kind`, `functions`, `main`
- **`app/Resolve.hs`** (43 lines): Reads build/abilities_*.tsv (ability, has-reference flag, tree or "-", text) on stdin.
  - fns: `split`, `main`
- **`app/Say.hs`** (263 lines): The circle: English, typed IR, English, typed IR.
  - fns: `main`, `fromIr`, `irOf`, `printed`, `readRows`, `groups`, `speak`, `sayBack`, `generated`, `everyCard`, `whyNot`, `textOf`, `units_`, `compareAgain`
- **`app/Types.hs`** (66 lines): Exploration: how many complete programs fit the typed IR, and is anything lost? Reads build/cards_*.tsv on stdin.
  - fns: `main`, `refused`, `sample`, `count`
- **`test/Laws.hs`** (84 lines): The test suite: laws that need no card data, so that they also run on a clean machine.
  - types: `Law`
  - fns: `main`, `wrong`, `roundTrip`, `damaged`, `fixtures`, `damages`, `replace`
- **`generated/Names.hs`** (33 lines): GENERATED by harness/gf_lexicon.py from the pinned bulk data.
  - fns: `subtypes`, `counters`, `manaSymbols`, `keywords0`, `keywordsCost`, `keywordsNum`, `keywordsNumCost`, `actions0`, `actionsNum`
- **`harness/census.py`** (55 lines): Clause census over every card (the work side): pattern counts, coverage curve, back-references.
  - fns: `main`
- **`harness/circle.py`** (48 lines): Parse the sentences that `say` made, with the same parser as the measurements: circle.py SAID OUT.
  - fns: `init`, `parse`
- **`harness/common.py`** (95 lines): Paths, the input, the split and small helpers.
  - fns: `path`, `sha256`, `split`, `write_json`, `jsonl`, `write_jsonl`, `pinned`, `input_path`, `bulk`, `_paper`, `in_scope`, `oracle_id`
- **`harness/convert.py`** (143 lines): Compiled cards in the engine's card language, checked with the engine's own tool.
  - fns: `headers_of`, `uuid`, `tool`, `normal`, `main`
- **`harness/draft.py`** (284 lines): Drafts of cards for an agent to review (arch: fragarach.tiers, authoring.designed.*).
  - fns: `slug`, `plain`, `gap_map`, `commit`, `printed_lines`, `starts`, `place`, `ability_groups`, `main`
- **`harness/gates.py`** (187 lines): The green gates of a step (docs/design/plan.md), against a snapshot taken before it.
  - fns: `passes_hash`, `ir_files`, `save`, `quick_cards`, `cards`, `numbers`, `check`
- **`harness/gf_lexicon.py`** (94 lines): Write the generated GF lexicon (generated/gf/Lexicon.gf, LexiconEng.gf) from the word lists, and the
  - fns: `main`
- **`harness/grammar_diff.py`** (256 lines): Which sentences can a grammar change affect? Used by measure.py when PARSE=changed (bin/gates run).
  - types: `_Rule`
  - fns: `rules`, `types`, `_or`, `_and`, `_cap`, `string_fields`, `alternatives`, `compare`
- **`harness/grammar_stats.py`** (23 lines): Size of the grammar: categories, functions, idioms (from the abstract syntax sources).
  - fns: `funs`, `cats`
- **`harness/lexicon.py`** (108 lines): Generate the word lists and the GF lexicon from the bulk data (common.input_path).
  - fns: `faces`, `plural_candidates`, `build`, `main`
- **`harness/lost.py`** (58 lines): What the IR forgets, which the round-trip law cannot see: lost.py SAID_TXT [EXAMPLES].
  - fns: `meaning`, `main`
- **`harness/measure.py`** (220 lines): Parse, count parses and check the round trip: `measure.py work` (every card: the blind split, with its dev and
  - fns: `init`, `analyse`, `parse_all`, `affected`, `analyse_all`, `rates`, `main`
- **`harness/missing.py`** (59 lines): Which words does the typed IR still lack, and what is each worth?
- **`harness/oracle.py`** (44 lines): Oracle text to the typed IR, for other software: `bin/oracle read < CARDS`.
  - fns: `cards_in`, `main`
- **`harness/oracle_text.py`** (225 lines): Oracle text -> normalized units.
  - types: `Words`
  - fns: `strip_reminder`, `self_names`, `self_refs`, `groups`, `keyword_parts`, `sentences`, `tokens`, `back_reference`, `clauses`, `units`
- **`harness/parse_worker.py`** (26 lines): One parser process of measure.py: reads texts (one JSON string a line), writes results (one JSON list a line).
- **`harness/patterns.py`** (30 lines): Clause patterns: a tokenized clause with its open-class items replaced by slots.
  - types: `Slots`
- **`harness/prepare.py`** (26 lines): One record per card, in build/work.jsonl.
  - fns: `main`
- **`harness/references.py`** (144 lines): Where do back-references point? Classifies every referring expression in set-aside sentences of the
  - fns: `phrases`, `mentions`, `fits`, `classify`, `main`
- **`harness/review_sheet.py`** (179 lines): A page for a human reader: random parsed sentences of the work set, with what the grammar understood in
  - fns: `tree`, `say`, `pretty`, `main`
- **`harness/sorts.py`** (40 lines): Exploration: could the core programs be typed? Infers one sort per word and per argument place from use alone, by
- **`harness/wording.py`** (74 lines): Is what `say` renders the wording that Oracle prints? `wording.py SAID CARDS SAMPLE` (work only: it reads card text).
  - fns: `blocks`, `sentences`, `main`
- **`tracker/build.py`** (202 lines): The tracker's data: build.py.
  - fns: `scryfall`, `plain`, `unescape`, `engine_card`, `rust`, `compiled`, `engine`, `main`
- **`grammar/Cats.gf`** (9 lines): Categories.
- **`grammar/CatsEng.gf`** (8 lines)
- **`grammar/Oracle.gf`** (775 lines): Abstract syntax of the seed fragment.
- **`grammar/OracleEng.gf`** (1044 lines): English concrete syntax over the normalized token format.
- **`grammar/ResEng.gf`** (46 lines): English morphology and token helpers for the normalized Oracle text format (harness/oracle_text.py).
