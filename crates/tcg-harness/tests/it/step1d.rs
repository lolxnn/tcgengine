//! Master plan step 1d: forms that had an effect in some contexts and silently none in others
//! (`docs/reports/2026-12-01-step-1d-audit.md`). Each test is one audit item: made to work, or
//! refused at compile or load time with the rule.

use tcg_harness::{P0, Spec};
use tcg_kernel::*;

fn prelude() -> tcg_lang::Prelude {
    tcg_lang::load_prelude(&std::fs::read_to_string("../../cards/prelude.card").unwrap()).unwrap()
}

fn cards(src: &str) -> Vec<tcg_ir::CardDef> {
    tcg_lang::compile_source(src, &prelude()).unwrap()
}

/// The compiler's error for a card that must be refused.
fn refused(src: &str) -> String {
    match tcg_lang::compile_source(src, &prelude()) {
        Ok(_) => panic!("compiled, but must be refused:\n{src}"),
        Err(e) => e.iter().map(|e| e.message.as_str()).collect::<Vec<_>>().join("; "),
    }
}

/// Each probe body, put in a test card, is refused with a message naming `rule`; each `kept` one
/// still compiles.
fn probes(refuse: &[(&str, &str)], kept: &[&str]) {
    let card = |body: &str| format!("(card \"Probe\" (cost {{0}}) (types creature) (pt 1 1) {body})");
    for (body, rule) in refuse {
        let e = refused(&card(body));
        assert!(e.contains(rule), "{body}: refused with {e:?}, not naming {rule}");
    }
    for body in kept {
        if let Err(e) = tcg_lang::compile_source(&card(body), &prelude()) {
            panic!("{body}: must still compile: {e:?}");
        }
    }
}

/// The capability gate's verdict on each card of `src` (`Err` names the rule).
fn gated(src: &str) -> Vec<Result<(), String>> {
    let defs = cards(src);
    let n = defs.len();
    let db = tcg_kernel::CardDb::with_keywords(defs, prelude().keywords().unwrap()).unwrap();
    (0..n).map(|i| db.support(tcg_kernel::CardId(i as u32)).cloned().expect("a card")).collect()
}

fn named(d: &tcg_harness::Driver, name: &str) -> Option<ObjectId> {
    d.game.battlefield().iter().copied().find(|&o| d.game.chars(o).is_some_and(|c| c.name == name))
}

// ---- Item 9: `:total` sums the events' amounts --------------------------------------------------

/// "Whenever one or more tokens are created / mana is added …, … that much": `:total` is the sum of
/// the batch's amounts, the number of tokens or of mana, not the number of events.
/// CR: 603.2c, 111.1, 106.4
#[test]
fn total_sums_tokens_and_mana() {
    let src = r#"(card "Test Token Tally" (cost {0}) (types enchantment)
  (triggered (one-or-more (tokens-created you) :total n) (gain-life you n)))
(card "Test Mana Tally" (cost {0}) (types enchantment)
  (triggered (one-or-more (adds-mana you) :total n) (gain-life you n)))
(card "Test Swarm" (cost {0}) (types sorcery)
  (spell (create-tokens 3 (token "Bug" (types creature) (subtypes insect) (pt 1 1)))))
(card "Test Ritual" (cost {0}) (types instant) (spell (add-mana you {G}{G}{G})))"#;
    for (tally, spell) in [("Test Token Tally", "Test Swarm"), ("Test Mana Tally", "Test Ritual")] {
        let mut d = tcg_harness::scenario_with(
            cards(src),
            Spec { battlefield: vec![tally], hand: vec![spell], ..Spec::default() },
            Spec::default(),
        );
        d.cast(P0, spell, &[], vec![]);
        d.pass_until(|g| g.stack_len() == 0);
        assert_eq!(d.game.life(P0), 23, "{tally}: the total of the batch");
    }
}

// ---- Item 10: "can't be destroyed" stops a destruction that can't be regenerated ----------------

/// `(forbid (destroyed …))`, "can't be destroyed", stops every destruction; only regeneration (a
/// replacement) ignores one that "can't be regenerated".
/// CR: 701.8a, 701.19c, 101.2
#[test]
fn forbid_destroyed_stops_a_no_regenerate_destruction() {
    let src = r#"(card "Test Sturdy" (cost {0}) (types creature) (pt 1 1)
  (static (forbid (destroyed _ (is this)))))
(card "Test Doom" (cost {0}) (types instant)
  (spell (target t (permanents creature)) (destroy t :no-regenerate)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Test Sturdy"], hand: vec!["Test Doom"], ..Spec::default() },
        Spec::default(),
    );
    let sturdy = named(&d, "Test Sturdy").unwrap();
    d.cast(P0, "Test Doom", &[TargetChoice::Object(sturdy)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert!(named(&d, "Test Sturdy").is_some(), "it can't be destroyed");
}

// ---- Item 18: `grant-own` after an `opening-hand` field ---------------------------------------

/// An `opening-hand` action is one of the card's abilities: a `hidden` one written after it is
/// granted by its own index, not the one before it.
/// CR: 613.1f, 103.6
#[test]
fn grant_own_counts_an_opening_hand_action() {
    let src = r#"(card "Test Early" (cost {0}) (types creature) (pt 1 1)
  (opening-hand (delayed (step-begins precombat-main :of you) :once (add-mana you {G})))
  (hidden wings (keyword flying))
  (activated (cost {0}) (effect :end-of-turn (affect this (grant-own wings)))))"#;
    let c = &cards(src)[0];
    let text = format!("{:?}", c.abilities);
    let i: usize = text.split("GrantOwn(").nth(1).and_then(|s| s.split(')').next()).unwrap().parse().unwrap();
    assert!(matches!(c.abilities[i], tcg_ir::Ability::Hidden(_)), "GrantOwn({i}) names {:?}", c.abilities[i]);
}

// ---- Item 30: `counters-of-kind` looks back ------------------------------------------------------

/// A creature sacrificed as a cost is read as it last existed: its counters are still counted.
/// CR: 608.2h, 122.1
#[test]
fn counters_of_kind_reads_a_departed_object() {
    let src = r#"(card "Test Pet" (cost {0}) (types creature) (pt 1 1))
(card "Test Feed" (cost {0}) (types sorcery)
  (spell (target t (permanents creature)) (put-counters t +1/+1 3)))
(card "Test Offering" (cost {0}) (types sorcery)
  (spell
    (additional-cost (cost (sacrifice c (permanents (and creature (controlled-by you))))))
    (gain-life you (counters-of-kind c 0))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Test Pet"], hand: vec!["Test Feed", "Test Offering"], ..Spec::default() },
        Spec::default(),
    );
    let pet = named(&d, "Test Pet").unwrap();
    d.cast(P0, "Test Feed", &[TargetChoice::Object(pet)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    d.cast(P0, "Test Offering", &[], vec![Response::Object(pet)]);
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(d.game.life(P0), 23, "three +1/+1 counters, as it last existed");
}

// ---- Item 34: `excess-damage` is this damage's ---------------------------------------------------

/// "The excess damage dealt this way": damage with no excess is 0, not the excess of an earlier
/// damage event to the same permanent.
/// CR: 120.10, 120.6
#[test]
fn excess_damage_is_zero_when_this_damage_has_none() {
    let src = r#"(card "Test Wall" (cost {0}) (types creature) (pt 1 1) (keyword indestructible))
(card "Test Blast" (cost {0}) (types instant)
  (spell (target t (permanents creature)) (damage this 3 t) (gain-life you (excess-damage t))))
(card "Test Ping" (cost {0}) (types instant)
  (spell (target t (permanents creature))
    (effect :end-of-turn (affect t (modify-pt 0 10)))
    (damage this 1 t)
    (gain-life you (excess-damage t))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Test Wall"], hand: vec!["Test Blast", "Test Ping"], ..Spec::default() },
        Spec::default(),
    );
    let wall = named(&d, "Test Wall").unwrap();
    d.cast(P0, "Test Blast", &[TargetChoice::Object(wall)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(d.game.life(P0), 22, "3 damage to a 1/1: 2 excess");
    d.cast(P0, "Test Ping", &[TargetChoice::Object(wall)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(d.game.life(P0), 22, "1 damage to a 1/11 with 3 damage: no excess");
}

// ---- Item 35: recorded information, looked back at -----------------------------------------------

/// A countered spell is read as it last existed on the stack: what it targeted, and that it was a
/// spell.
/// CR: 608.2h, 115.9b, 115.9c
#[test]
fn a_countered_spell_is_read_as_it_last_existed() {
    let src = r#"(card "Test Pet" (cost {0}) (types creature) (pt 1 1))
(card "Test Bolt" (cost {0}) (types instant)
  (spell (target t (permanents creature)) (damage this 1 t)))
(card "Test Negate" (cost {0}) (types instant)
  (spell (target s (spells any)) (counter s)
    (if (was s (targets creature)) (gain-life you 1))
    (if (was s (targets-only creature)) (gain-life you 2))
    (if (was s spell) (gain-life you 4))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Test Pet"], hand: vec!["Test Bolt", "Test Negate"], ..Spec::default() },
        Spec::default(),
    );
    let pet = named(&d, "Test Pet").unwrap();
    d.cast(P0, "Test Bolt", &[TargetChoice::Object(pet)], vec![]);
    let bolt = d.game.view(Audience::Omniscient).stack[0].id;
    d.cast(P0, "Test Negate", &[TargetChoice::Object(bolt)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(d.game.life(P0), 27, "targets, targets-only and spell, as it last existed");
}

/// An Aura sacrificed as a cost is read as it last existed: what it was attached to.
/// CR: 608.2h, 301.5a
#[test]
fn attached_to_reads_a_departed_attachment() {
    let src = r#"(card "Test Pet" (cost {0}) (types creature) (pt 1 1))
(card "Test Charm" (cost {0}) (types enchantment) (subtypes aura) (enchant creature))
(card "Test Offering" (cost {0}) (types sorcery)
  (spell
    (additional-cost (cost (sacrifice c (permanents (and (subtype aura) (controlled-by you))))))
    (if (was c (attached-to (permanents creature))) (gain-life you 3))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Test Pet"], hand: vec!["Test Charm", "Test Offering"], ..Spec::default() },
        Spec::default(),
    );
    let pet = named(&d, "Test Pet").unwrap();
    d.cast(P0, "Test Charm", &[TargetChoice::Object(pet)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let charm = named(&d, "Test Charm").unwrap();
    d.cast(P0, "Test Offering", &[], vec![Response::Object(charm)]);
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(d.game.life(P0), 23, "it was attached to a creature");
}

// ---- Items 4-8, 11, 12: patterns and their hosts -------------------------------------------------

/// A pattern its host never reads is refused: a trigger-only event under `replace` or `forbid` (4),
/// a change the event has nothing for (5), options a delayed trigger, a trigger modifier or a count
/// doesn't read (6), options on a state trigger (7), `:each-object` with no object (8), a
/// `(:next-time)` effect that isn't a replacement (11), `:until-control-lost` affecting no object (12).
/// CR: 614.1, 101.2, 603.7, 603.2d, 502.3, 506.5, 603.8, 603.2c, 602.2b, 615.8, 611.2a
#[test]
fn patterns_their_hosts_dont_read_are_refused() {
    probes(
        &[
            ("(static (forbid (becomes-tapped _ (is this))))", "101.2"),
            ("(static (replace (attacks _ (is this)) (instead)))", "614.1"),
            ("(static (replace (wins-game you) (instead)))", "614.1"),
            ("(static (replace (dies _ (is this)) (modify tapped)))", "614.1"),
            ("(static (replace (draws you) (modify (amount 2))))", "614.1"),
            ("(triggered (untaps _ (is this) :untap-step) (gain-life you 1))", "502.3"),
            ("(triggered (enters _ (is this)) (delayed (state (> (life you) 30)) :once (gain-life you 1)))", "603.8"),
            ("(static (trigger-mod (attacks _ creature :alone) (additional 1)))", "506.5"),
            ("(static (trigger-mod (state (> (life you) 30)) (suppress)))", "603.8"),
            ("(triggered (enters _ (is this)) (gain-life you (this-turn (activates _))))", "602.2b"),
            ("(triggered (activates _ :by you) :nth 2 (gain-life you 1))", "602.2b"),
            ("(triggered (state (> (life you) 30)) :once-each-turn (gain-life you 1))", "603.8"),
            ("(triggered (one-or-more (draws you) :each-object) (gain-life you 1))", "603.2c"),
            ("(triggered (enters _ (is this)) (effect (:next-time) (affect (players) (cant-gain-life))))", "615.8"),
            (
                "(triggered (enters _ (is this)) (effect :until-control-lost (affect (players) (cant-gain-life))))",
                "611.2a",
            ),
        ],
        &[
            "(static (forbid (loses-game you)))",
            "(static (forbid (wins-game you)))",
            "(static (replace (enters _ (is this)) (modify tapped)))",
            "(static (replace (draws you) (instead)))",
            "(static (forbid (untaps _ (is this) :untap-step)))",
            "(triggered (enters _ (is this)) (delayed (attacks _ (is this) :alone) :once (gain-life you 1)))",
            "(static (trigger-mod (attacks _ creature) (additional 1)))",
            "(triggered (state (> (life you) 30)) (gain-life you 1))",
            "(triggered (one-or-more (dies _ creature) :each-object) (gain-life you 1))",
            "(triggered (enters _ (is this)) (effect :until-control-lost (affect this (modify-pt 1 1))))",
        ],
    );
}

/// A delayed "whenever … attacks alone" reads the declaration's other attackers.
/// CR: 506.5, 603.7
#[test]
fn a_delayed_trigger_reads_attacks_alone() {
    let src = r#"(card "Test Pet" (cost {0}) (types creature) (pt 1 1))
(card "Test Plan" (cost {0}) (types sorcery)
  (spell (delayed (attacks _ creature :alone) :this-turn (gain-life you 5))))"#;
    for n in [1usize, 2] {
        let mut d = tcg_harness::scenario_with(
            cards(src),
            Spec { battlefield: vec!["Test Pet"; n], hand: vec!["Test Plan"], ..Spec::default() },
            Spec::default(),
        );
        d.cast(P0, "Test Plan", &[], vec![]);
        d.pass_until(|g| g.stack_len() == 0);
        let pets: Vec<ObjectId> = d
            .game
            .battlefield()
            .iter()
            .copied()
            .filter(|&o| d.game.chars(o).is_some_and(|c| c.name == "Test Pet"))
            .collect();
        d.pass_until(|g| g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Declare(DeclareKind::Attackers))));
        for &pet in &pets {
            d.answer(Response::Attack { attacker: pet, defender: tcg_harness::P1 });
        }
        let mut legal = Vec::new();
        d.game.legal(&mut legal);
        if legal.contains(&Response::Done) {
            d.answer(Response::Done);
        }
        d.pass_until(|g| g.stack_len() == 0 && g.step() == Some(Step::DeclareBlockers));
        assert_eq!(d.game.life(P0), if n == 1 { 25 } else { 20 }, "{n} attacker(s)");
    }
}

/// "… abilities don't trigger" stops a state trigger too.
/// CR: 603.2d, 603.8
#[test]
fn trigger_suppression_stops_a_state_trigger() {
    let src = r#"(card "Test Watch" (cost {0}) (types enchantment)
  (triggered (state (< (life you) 100)) (gain-life you 1)))
(card "Test Hush" (cost {0}) (types enchantment)
  (static (trigger-mod any :of (permanents enchantment) (suppress))))"#;
    for hush in [false, true] {
        let bf = if hush { vec!["Test Watch", "Test Hush"] } else { vec!["Test Watch"] };
        let mut d =
            tcg_harness::scenario_with(cards(src), Spec { battlefield: bf, ..Spec::default() }, Spec::default());
        d.pass_until(|g| g.stack_len() > 0 || g.turn_number() > 1);
        d.pass_until(|g| g.stack_len() == 0);
        assert_eq!(d.game.life(P0) > 20, !hush, "suppressed: {hush}");
    }
}

// ---- Items 13-17, 19-25: statements and abilities ------------------------------------------------

/// Statements and abilities the kernel would silently not do are refused by the compiler: `yield`
/// with nothing to add to (13), `as` on a verb inside `together` (14), a verb on `this` in
/// `as-enters` (15), an option given twice (16), a second card field or `enchant`'s extra argument
/// (17), a hidden `enchant` (19), `:ignore` on a rule that doesn't affect players (21), a spell's cost
/// that taps or removes counters (22), an activated or static ability in a zone it never functions
/// in (24).
/// CR: 101.4, 614.12a, 400.7, 601.2f, 103.6, 702.5a, 116.2d, 107.5, 113.6b
#[test]
fn statements_and_abilities_that_do_nothing_are_refused() {
    probes(
        &[
            (
                "(triggered (enters _ (is this)) (for-each p (players) (yield (permanents (controlled-by p)))))",
                "adds to nothing",
            ),
            ("(triggered (enters _ (is this)) (together (as t (tap (permanents creature))) (untap t)))", "101.4"),
            ("(static (replace (enters _ (is this)) (as-enters (tap this))))", "614.12a"),
            (
                "(triggered (enters _ (is this)) :if (> (life you) 1) :if (> (life you) 2) (gain-life you 1))",
                "given twice",
            ),
            ("(opening-hand (gain-life you 1)) (opening-hand (gain-life you 2))", "103.6"),
            ("(enchant creature) (enchant land)", "702.5a"),
            ("(enchant creature land)", "702.5a"),
            ("(additional-cost (cost (tap)))", "107.5"),
            ("(additional-cost (cost (pay-life 1))) (additional-cost (cost (pay-life 2)))", "601.2f"),
            (
                "(hidden e (enchant land)) (activated (cost {1}) (effect :end-of-turn (affect this (grant-own e))))",
                "702.5a",
            ),
            ("(static :ignore (cost {1}) (affect (permanents creature) (modify-pt 1 1)))", "116.2d"),
            ("(activated (cost {1}) :zone library (gain-life you 1))", "113.6b"),
            ("(static :zone library (affect (players) (cant-gain-life)))", "113.6b"),
        ],
        &[
            "(triggered (enters _ (is this)) (as got (for-each p (players) (yield (permanents (controlled-by p))))) (destroy got))",
            "(triggered (enters _ (is this)) (as t (together (tap (permanents creature)))) (untap t))",
            "(static (replace (enters _ (is this)) (as-enters (enter-tapped))))",
            "(enchant creature)",
            "(additional-cost (cost (pay-life 1)))",
            "(static :ignore (cost {2}) (affect (players) (cant-gain-life)))",
            "(activated (cost {1}) :zone graveyard (gain-life you 1))",
        ],
    );
    let e = refused(
        r#"(card "Probe" (cost {0}) (types sorcery) (spell (additional-cost (cost (remove-counters +1/+1 1))) (gain-life you 1)))"#,
    );
    assert!(e.contains("107.5"), "{e}");
}

/// A search of a library for up to N cards with no stated quality is refused: a search simply for "a
/// card" must find one (step 5's error class "a search for a card written as up to one"). A search for a
/// quality, `search-any`, `search-any-of`, and a choice that isn't hidden are kept.
/// CR: 701.23d, 701.23b
#[test]
fn a_search_for_a_card_written_as_up_to_one_is_refused() {
    let t = |body: &str| format!("(triggered (enters _ (is this)) {body})");
    let refused = [
        t("(search c you library any 1) (move c :to hand)"),
        t("(target o (opponents)) (search-of c you o library any 1) (exile c)"),
        t("(choose c (cards-in you library) :by you :up-to 2 :hidden) (move c :to hand)"),
    ];
    let kept = [
        t("(search c you library land 1) (move c :to hand)"),
        t("(search-any c you 1) (move c :to hand)"),
        t("(target o (opponents)) (search-any-of c you o 1) (exile c)"),
        t("(search c you graveyard creature 1) (move c :to hand)"),
        t("(choose c (cards-in you library) :by you :up-to 1) (move c :to hand)"),
    ];
    probes(
        &refused.iter().map(|b| (b.as_str(), "701.23d")).collect::<Vec<_>>(),
        &kept.iter().map(String::as_str).collect::<Vec<_>>(),
    );
}

/// Abilities the capability gate refuses as the card database loads: a spell text for an alternative
/// cost the card doesn't have (20), a timing option on a mana ability or a turn limit on a triggered
/// mana ability (23), a permanent card's own cost change or "can't be countered" off the stack (25),
/// and a hidden mana ability outside the battlefield (19).
/// CR: 118.9, 702.96a, 602.5d, 605.1b, 603.2h, 601.2f, 113.6g, 605.1a
#[test]
fn abilities_the_gate_refuses() {
    let src = r#"(card "Test Via" (cost {1}) (types sorcery)
  (spell (gain-life you 1))
  (spell :via overload (gain-life you 2)))
(card "Test Overload" (cost {1}) (types sorcery) (keyword overload {3})
  (spell (gain-life you 1))
  (spell :via overload (gain-life you 2)))
(card "Test Sorcery Mana" (cost {1}) (types artifact)
  (activated (cost (tap)) :sorcery (add-mana you {G})))
(card "Test Once Mana" (cost {1}) (types artifact)
  (triggered (becomes-tapped _ (and land (controlled-by you)) :for-mana) :once-each-turn (add-mana you {G})))
(card "Test Cheap" (cost {3}) (types creature) (pt 1 1) (static (cost-reduction (is this) 1)))
(card "Test Cheap Stack" (cost {3}) (types creature) (pt 1 1) (static :zone stack (cost-reduction (is this) 1)))
(card "Test Sure" (cost {3}) (types creature) (pt 1 1) (static (affect this (cant-be-countered))))
(card "Test Hidden Mana" (cost {1}) (types artifact)
  (hidden m (activated (cost (tap)) :zone graveyard (add-mana you {G})))
  (activated (cost {1}) (effect :end-of-turn (affect this (grant-own m)))))"#;
    let g = gated(src);
    for (i, rule) in [(0, "118.9"), (2, "602.5d"), (3, "603.2h"), (4, "113.6g"), (6, "113.6g"), (7, "605.1a")] {
        assert!(g[i].as_ref().is_err_and(|e| e.contains(rule)), "card {i}: {:?}", g[i]);
    }
    assert_eq!(g[1], Ok(()), "overload's spell text with the keyword");
    assert_eq!(g[5], Ok(()), "a cost reduction on the stack");
}

// ---- Items 26-28: verbs --------------------------------------------------------------------------

/// A verb that reads one object given a set (26), `exile-until` in a spell (27), and `move` options
/// for another destination (28) are refused.
/// CR: 707.12, 702.95a, 610.3, 110.5b, 110.2a, 712.11a, 401.4
#[test]
fn verbs_that_would_do_nothing_are_refused() {
    let enters = |body: &str| format!("(triggered (enters _ (is this)) {body})");
    let refuse = [
        (enters("(copy-card (cards-in you graveyard))"), "expected"),
        (enters("(pair this (permanents creature))"), "expected"),
        (enters("(move (permanents creature) :to graveyard :tapped)"), "110.5b"),
        (enters("(move (permanents creature) :to hand :under you)"), "110.2a"),
        (enters("(move (permanents creature) :to exile :transformed)"), "712.11a"),
        (enters("(move (permanents creature) :to graveyard :position bottom)"), "401.4"),
    ];
    let kept = [
        enters("(target t (cards-in you graveyard)) (copy-card t)"),
        enters("(move (permanents creature) :to library :position bottom)"),
        enters("(move (cards-in you graveyard) :to battlefield :tapped :under you)"),
    ];
    let refuse: Vec<(&str, &str)> = refuse.iter().map(|(b, r)| (b.as_str(), *r)).collect();
    let kept: Vec<&str> = kept.iter().map(String::as_str).collect();
    probes(&refuse, &kept);
    let src = r#"(card "Test Banish" (cost {1}) (types sorcery)
  (spell (target t (permanents creature)) (exile-until t)))
(card "Test Warden" (cost {1}) (types enchantment)
  (triggered (enters _ (is this)) (target t (permanents creature)) (exile-until t)))"#;
    let g = gated(src);
    assert!(g[0].as_ref().is_err_and(|e| e.contains("610.3")), "{:?}", g[0]);
    assert_eq!(g[1], Ok(()), "a permanent's exile-until");
}

// ---- Items 29, 31-33, 35, 36: expressions and predicates ------------------------------------------

/// Expressions and predicates that would read nothing are refused: `it` in an `affect` on players
/// (31), `players-or` outside a target slot (33), `paired` looked back at (35), a damage source or a
/// chosen type of the wrong type and a landwalk that names no land type (36); and, at load,
/// `(defending-player)` in a spell (29).
/// CR: 611.3a, 115.4, 702.95b, 608.2h, 205.3i, 702.14c, 802.2a
#[test]
fn expressions_that_read_nothing_are_refused() {
    probes(
        &[
            ("(static (affect (opponents) (cant-cast (controlled-by it))))", "611.3a"),
            ("(triggered (enters _ (is this)) (for-each t (players-or (permanents creature)) (tap this)))", "115.4"),
            ("(triggered (dies x (is this)) (if (was x paired) (gain-life you 1)))", "702.95b"),
            ("(triggered (dies _ paired) (gain-life you 1))", "702.95b"),
            ("(triggered (enters _ (is this)) (gain-life you (count (permanents (dealt-damage-by you)))))", "expected"),
            ("(static (affect this (landwalk dragon)))", "702.14c"),
        ],
        &[
            "(triggered (enters _ (is this)) (target t (players-or (permanents creature))) (damage this 1 t))",
            "(static (affect this (landwalk swamp)))",
            "(static (affect this (landwalk urzas)))",
            "(triggered (enters _ (is this)) (gain-life you (count (permanents (dealt-damage-by this)))))",
        ],
    );
    let g = gated(
        r#"(card "Test Ambush" (cost {1}) (types instant)
  (spell (target t (permanents (and creature (controlled-by (defending-player))))) (destroy t)))
(card "Test Raider" (cost {1}) (types creature) (pt 1 1)
  (triggered (attacks _ (is this)) (lose-life (defending-player) 1)))"#,
    );
    assert!(g[0].as_ref().is_err_and(|e| e.contains("802.2a")), "{:?}", g[0]);
    assert_eq!(g[1], Ok(()), "an attacking creature's defending player");
}

/// `it` in a legality modification is the creature it applies to: "can block only creatures with
/// power less than its power".
/// CR: 611.3a, 509.1b
#[test]
fn it_in_a_legality_modification_is_the_affected_creature() {
    let src = r#"(card "Test Wall" (cost {0}) (types creature) (pt 2 2)
  (static (affect this (can-block-only (power < (power it))))))
(card "Test Pup" (cost {0}) (types creature) (pt 1 1))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Test Wall"], ..Spec::default() },
        Spec { battlefield: vec!["Test Pup"], ..Spec::default() },
    );
    let wall = named(&d, "Test Wall").unwrap();
    let pup = named(&d, "Test Pup").unwrap();
    d.pass_until(|g| {
        g.active_player() == tcg_harness::P1
            && g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Declare(DeclareKind::Attackers)))
    });
    d.answer(Response::Attack { attacker: pup, defender: P0 });
    let mut legal = Vec::new();
    d.game.legal(&mut legal);
    if legal.contains(&Response::Done) {
        d.answer(Response::Done);
    }
    d.pass_until(|g| g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Declare(DeclareKind::Blockers))));
    let mut legal = Vec::new();
    d.game.legal(&mut legal);
    assert!(legal.contains(&Response::Block { blocker: wall, attacker: pup }), "a 1/1 has less power than the 2/2");
}

/// A permanent that left is read as it last existed: whether it was transformed.
/// CR: 701.27h, 608.2h
#[test]
fn transformed_reads_a_departed_permanent() {
    let src = r#"(card "Test Moon" (cost {0}) (types creature) (pt 1 1)
  (activated (cost {0}) (transform this))
  (back-face "Test Night" (types creature) (pt 2 2)))
(card "Test Offering" (cost {0}) (types sorcery)
  (spell
    (additional-cost (cost (sacrifice c (permanents (and creature (controlled-by you))))))
    (if (was c transformed) (gain-life you 3))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Test Moon"], hand: vec!["Test Offering"], ..Spec::default() },
        Spec::default(),
    );
    let moon = named(&d, "Test Moon").unwrap();
    let mut legal = Vec::new();
    d.game.legal(&mut legal);
    let act = legal.into_iter().find(|r| matches!(r, Response::Activate { source, .. } if *source == moon)).unwrap();
    d.answer(act);
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(d.game.chars(moon).map(|c| c.name.clone()), Some("Test Night".to_string()), "transformed");
    d.cast(P0, "Test Offering", &[], vec![Response::Object(moon)]);
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(d.game.life(P0), 23, "it was transformed as it last existed");
}

// ---- Items 37-42: modifications ------------------------------------------------------------------

/// Modifications the kernel would never read are refused: a permission to cast or play from where
/// casting isn't offered (37), an optional cost outside its spell's own stack static, a granted
/// casting keyword, `spend-only-from` in an effect (38, 41), `control` of spells (39), `no-mana-cost`
/// outside a copy's exceptions and `copy-enters-with` in a static (41), and a subject misfit (42);
/// and, at load, a token copy's exception that isn't a copiable value (41).
/// CR: 601.3, 305.1, 601.2b, 118.8, 106.3, 112.2, 608.2c, 707.9b, 707.9e, 613.1
#[test]
fn modifications_that_are_never_read_are_refused() {
    probes(
        &[
            ("(static :zone graveyard (affect this (may-cast :from library)))", "601.3"),
            ("(static (affect (cards-in (opponents) graveyard) (may-play)))", "601.3"),
            ("(static (affect this (optional-cost (cost {1}) :as extra)))", "601.2b"),
            ("(static (affect (permanents creature) (add-ability (keyword buyback (cost {2})))))", "118.8"),
            (
                "(triggered (enters _ (is this)) (effect :end-of-turn (affect (spells any) (spend-only-from creature))))",
                "106.3",
            ),
            ("(static (affect (spells any) (control you)))", "112.2"),
            ("(static (affect this (no-mana-cost)))", "707.9b"),
            ("(static (affect (players) (modify-pt 1 1)))", "613.1"),
            ("(static (affect this (cant-search)))", "rule about players"),
        ],
        &[
            "(static :zone graveyard (affect this (may-cast :from graveyard)))",
            "(static (affect (cards-in you graveyard creature) (may-play)))",
            "(static :zone stack (affect this (optional-cost (cost {1}) :as extra)))",
            "(static (affect (players) (cant-search)))",
        ],
    );
    let g = gated(
        r#"(card "Test Twin" (cost {1}) (types sorcery)
  (spell (target t (permanents creature)) (create-token-copy t :except ((modify-pt 1 1)))))
(card "Test Statue" (cost {1}) (types sorcery)
  (spell (target t (permanents creature)) (create-token-copy t :except ((set-base-pt 4 4) (no-mana-cost)))))"#,
    );
    assert!(g[0].as_ref().is_err_and(|e| e.contains("707.9b")), "{:?}", g[0]);
    assert_eq!(g[1], Ok(()), "copiable exceptions");
}

/// A player with protection from everything, or who can't be the target of what matches, isn't a
/// legal target of it: `(protection any)` and `cant-be-targeted-by` on players.
/// CR: 702.16j, 101.2, 115.4
#[test]
fn protection_and_cant_be_targeted_by_on_players() {
    for rule in ["(protection any)", "(cant-be-targeted-by any)"] {
        let src = format!(
            r#"(card "Test Veil" (cost {{0}}) (types enchantment) (static (affect you {rule})))
(card "Test Gift" (cost {{0}}) (types sorcery) (spell (target p (players)) (gain-life p 5)))"#
        );
        let mut d = tcg_harness::scenario_with(
            cards(&src),
            Spec { battlefield: vec!["Test Veil"], hand: vec!["Test Gift"], ..Spec::default() },
            Spec::default(),
        );
        let gift = d.find(P0, "Test Gift", false);
        d.answer(Response::Cast(gift));
        let mut legal = Vec::new();
        d.game.legal(&mut legal);
        assert!(!legal.contains(&Response::Target(TargetChoice::Player(P0))), "{rule}: {legal:?}");
        assert!(legal.contains(&Response::Target(TargetChoice::Player(tcg_harness::P1))), "{rule}: {legal:?}");
    }
}

/// A delayed triggered ability states its lifetime (the owner's decision O2): with none it is
/// refused, and `:forever` is the whole lifetime, so it takes no other.
/// CR: 603.7b
#[test]
fn a_delayed_ability_states_its_lifetime() {
    probes(
        &[
            ("(triggered (enters _ (is this)) (delayed (step-begins end) (gain-life you 1)))", "603.7b"),
            (
                "(triggered (enters _ (is this)) (delayed (step-begins end) :if (> (life you) 1) (gain-life you 1)))",
                "603.7b",
            ),
            (
                "(triggered (enters _ (is this)) (delayed (step-begins end) :forever :once (gain-life you 1)))",
                ":forever",
            ),
            (
                "(triggered (enters _ (is this)) (delayed (step-begins end) :next-turn :forever (gain-life you 1)))",
                ":forever",
            ),
        ],
        &[
            "(triggered (enters _ (is this)) (delayed (step-begins end) :forever (gain-life you 1)))",
            "(triggered (enters _ (is this)) (delayed (step-begins end) :once (gain-life you 1)))",
            "(triggered (enters _ (is this)) (delayed (step-begins end) :next-turn :once (gain-life you 1)))",
            "(triggered (enters _ (is this)) (delayed (step-begins end) :this-turn :if (> (life you) 1) (gain-life you 1)))",
        ],
    );
}
