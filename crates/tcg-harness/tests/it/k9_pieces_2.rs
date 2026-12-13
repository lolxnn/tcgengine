//! K9 missing pieces built in order of the cards they unblock (docs/ROADMAP.md, "How work is
//! ordered"), continued from `k9_pieces.rs`: each test is the piece's conformance check.

use tcg_harness::{Driver, P0, Spec};
use tcg_kernel::*;

fn cards(src: &str) -> Vec<tcg_ir::CardDef> {
    let prelude = tcg_lang::load_prelude(&std::fs::read_to_string("../../cards/prelude.card").unwrap()).unwrap();
    tcg_lang::compile_source(src, &prelude).unwrap()
}

fn legal(d: &Driver) -> Vec<Response> {
    let mut out = Vec::new();
    d.game.legal(&mut out);
    out
}

fn named(d: &Driver, name: &str) -> Option<ObjectId> {
    d.game.battlefield().iter().copied().find(|&o| d.game.chars(o).is_some_and(|c| c.name == name))
}

fn activatable(d: &Driver, source: ObjectId) -> bool {
    legal(d).iter().any(|r| matches!(r, Response::Activate { source: s, .. } if *s == source))
}

/// Activate the nth ability of `source` among those offered now.
fn activate_nth(d: &mut Driver, source: ObjectId, n: usize) {
    let acts: Vec<Response> =
        legal(d).into_iter().filter(|r| matches!(r, Response::Activate { source: s, .. } if *s == source)).collect();
    d.answer(acts[n].clone());
}

fn counters(d: &Driver, o: ObjectId, kind: &str) -> u32 {
    d.game
        .view(Audience::Omniscient)
        .battlefield
        .iter()
        .find(|x| x.id == o)
        .map_or(0, |x| x.counters.iter().filter(|(k, _)| k == kind).map(|(_, n)| *n).sum())
}

// ---- A delayed trigger transforms only what hasn't transformed since (701.27g) ---------------------

/// Two creatures leave the battlefield at once: Aang, at the Crossroads creates two delayed triggers
/// "transform Aang at the beginning of the next upkeep". The first transforms it; the second finds it
/// transformed since that delayed trigger was created and does nothing, so Aang stays Aang, Destined
/// Savior (its ruling). Delayed triggers used to be exempt from the check, and it flipped back.
/// CR: 701.27g, 603.7
#[test]
fn a_delayed_trigger_transforms_once() {
    let src = r#"(card "Test Wrath" (cost {0}) (types instant) (spell (destroy (permanents (and creature (subtype bear))))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Aang, at the Crossroads", "Grizzly Bears", "Grizzly Bears"],
            hand: vec!["Test Wrath"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let aang = named(&d, "Aang, at the Crossroads").unwrap();
    d.cast(P0, "Test Wrath", &[], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    // Through the next upkeep, until both delayed triggers have resolved.
    d.pass_until(|g| {
        g.turn_number() >= 2 && g.stack_len() == 0 && g.step().is_some_and(|s| !matches!(s, Step::Untap | Step::Upkeep))
    });
    assert_eq!(
        d.game.chars(aang).map(|c| c.name.clone()),
        Some("Aang, Destined Savior".to_string()),
        "transformed once"
    );
}

// ---- `modified` looking back (step 1d) -----------------------------------------------------------

/// A creature sacrificed as a cost is read as it last existed: its Aura, put into its owner's
/// graveyard by state-based actions before the spell resolves, still made it modified (700.9, 608.2h).
/// CR: 700.9, 608.2h, 704.5m
#[test]
fn modified_looks_back_at_an_aura_that_left_with_it() {
    let src = r#"(card "Test Pet" (cost {0}) (types creature) (pt 1 1))
(card "Test Charm" (cost {0}) (types enchantment) (subtypes aura) (enchant creature)
  (static (affect (enchanted) (modify-pt 1 1))))
(card "Test Offering" (cost {0}) (types sorcery)
  (spell
    (additional-cost (cost (sacrifice c (permanents (and creature (controlled-by you))))))
    (if (was c modified) (gain-life you 3))))"#;
    for (aura, life) in [(true, 23), (false, 20)] {
        let hand = if aura { vec!["Test Charm", "Test Offering"] } else { vec!["Test Offering"] };
        let mut d = tcg_harness::scenario_with(
            cards(src),
            Spec { battlefield: vec!["Test Pet"], hand, ..Spec::default() },
            Spec::default(),
        );
        let pet = named(&d, "Test Pet").unwrap();
        if aura {
            d.cast(P0, "Test Charm", &[TargetChoice::Object(pet)], vec![]);
            d.pass_until(|g| g.stack_len() == 0);
            assert_eq!(d.game.chars(pet).and_then(|c| c.power), Some(2), "the Aura is attached");
        }
        d.cast(P0, "Test Offering", &[], vec![Response::Object(pet)]);
        d.pass_until(|g| g.stack_len() == 0);
        assert_eq!(d.game.life(P0), life, "with an Aura: {aura}");
    }
}

/// A player who gains protection from everything can't be enchanted: an Aura on them is put into
/// its owner's graveyard as a state-based action (702.16j, 704.5m).
/// CR: 702.16j, 704.5m
#[test]
fn protection_from_everything_sheds_an_aura_on_a_player() {
    let src = r#"(card "Test Curse" (cost {0}) (types enchantment) (subtypes aura curse) (enchant player))
(card "Test Veil" (cost {0}) (types instant)
  (spell (effect :end-of-turn (affect (opponents) (protection-from-everything)))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { hand: vec!["Test Curse", "Test Veil"], ..Spec::default() },
        Spec::default(),
    );
    d.cast(P0, "Test Curse", &[TargetChoice::Player(tcg_harness::P1)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert!(named(&d, "Test Curse").is_some(), "the curse enchants the opponent");
    d.cast(P0, "Test Veil", &[], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert!(named(&d, "Test Curse").is_none(), "an Aura can't stay on a player with protection from everything");
}

/// An X or a choice of cost in a mana ability's cost, or in a cost to ignore a rule, is refused as the
/// card database loads: those costs are paid without the casting path's folding, and paying one used
/// to reach `unreachable!` (step 1d). A plain mana ability's cost is fine.
/// CR: 605.3a, 116.2d, 601.2b
#[test]
fn unfolded_cost_parts_in_mana_abilities_are_refused() {
    let src = r#"(card "Test X Mana" (cost {2}) (types artifact)
  (activated (cost (tap) (mana-x 1)) (add-mana you {G}{G})))
(card "Test Choice Mana" (cost {2}) (types artifact)
  (activated (cost (one-of (cost (tap)) (cost (pay-life 1)))) (add-mana you {R})))
(card "Test X Ignore" (cost {2}) (types artifact)
  (static :ignore (cost (mana-x 2)) (affect (players) (cant-gain-life))))
(card "Test Plain Mana" (cost {2}) (types artifact)
  (activated (cost (tap) (pay-life 1)) (add-mana you {B})))"#;
    let prelude = tcg_lang::load_prelude(&std::fs::read_to_string("../../cards/prelude.card").unwrap()).unwrap();
    let db = tcg_kernel::CardDb::with_keywords(cards(src), prelude.keywords().unwrap()).unwrap();
    let support: Vec<Result<(), String>> =
        (0..4).map(|i| db.support(tcg_kernel::CardId(i)).cloned().expect("a card")).collect();
    for (i, rule) in [(0, "605.3a"), (1, "605.3a"), (2, "116.2d")] {
        assert!(support[i].as_ref().is_err_and(|e| e.contains(rule)), "card {i}: {:?}", support[i]);
    }
    assert_eq!(support[3], Ok(()), "a plain mana ability");
}

// ---- One target for each player, rechecked (608.2b) ------------------------------------------

/// "For each player, … target creature that player controls": a target whose controller changed
/// before resolution isn't that player's any more and is illegal (the spell, with no other target,
/// doesn't resolve). "Creatures controlled by different players": the target that changed is illegal
/// only if it now shares a controller with another target (the owner's decision, 2026-11-30), so
/// here it is still exiled.
/// CR: 608.2b, 601.2c
#[test]
fn one_target_for_each_player_is_rechecked() {
    let src = r#"(card "Test Each" (cost {0}) (types instant)
  (spell (target ts (permanents creature) :up-to 3 :one-each controller) (exile ts)))
(card "Test Apart" (cost {0}) (types instant)
  (spell (target ts (permanents creature) :up-to 2 :one-each different-controllers) (exile ts)))
(card "Test Steal" (cost {0}) (types instant)
  (spell (target t creature-permanent) (effect :forever (affect t (control you)))))"#;
    for (spell, exiled) in [("Test Each", false), ("Test Apart", true)] {
        let mut d = tcg_harness::scenario_with(
            cards(src),
            Spec { hand: vec![spell, "Test Steal"], ..Spec::default() },
            Spec { battlefield: vec!["Grizzly Bears"], ..Spec::default() },
        );
        let bears = named(&d, "Grizzly Bears").unwrap();
        let o = d.find(P0, spell, false);
        d.answer(Response::Cast(o));
        d.answer(Response::Target(TargetChoice::Object(bears)));
        // (The only creature: the slot closes, and the {0} spell is cast.)
        assert_eq!(d.game.stack_len(), 1);
        d.cast(P0, "Test Steal", &[TargetChoice::Object(bears)], vec![]);
        d.pass_until(|g| g.stack_len() == 0);
        assert_eq!(named(&d, "Grizzly Bears").is_none(), exiled, "{spell}");
    }
}

// ---- Earthbend -------------------------------------------------------------------------------

/// Pass priority, choosing `target` whenever it is offered as a target, until the stack is empty.
fn resolve_targeting(d: &mut Driver, target: ObjectId) {
    for _ in 0..200 {
        let l = legal(d);
        if l.contains(&Response::Target(TargetChoice::Object(target))) {
            d.answer(Response::Target(TargetChoice::Object(target)));
            continue;
        }
        if d.game.stack_len() == 0 {
            return;
        }
        d.pass_until(|g| g.stack_len() == 0 || g.pending().is_some_and(|p| !matches!(p.kind, DecisionKind::Priority)));
    }
}

/// Earthbend 2: the land becomes a 0/0 creature with haste (still a land) with two +1/+1 counters,
/// and "whenever you earthbend" triggers. Destroyed or exiled, it returns to the battlefield
/// tapped, a new object: a land again, not a creature, without counters.
/// CR: 701.66a, 701.66b, 400.7
#[test]
fn earthbend_animates_a_land_that_returns() {
    let src = r#"(card "Test Kill" (cost {0}) (types instant) (spell (target t creature-permanent) (destroy t)))
(card "Test Banish" (cost {0}) (types instant) (spell (target t creature-permanent) (exile t)))
(card "Test Watcher" (cost {0}) (types enchantment) (triggered (acts you :action earthbend) (gain-life you 3)))"#;
    for removal in ["Test Kill", "Test Banish"] {
        let mut d = tcg_harness::scenario_with(
            cards(src),
            Spec {
                battlefield: vec!["Forest", "Forest", "Forest", "Wastes", "Test Watcher"],
                hand: vec!["Earthbending Student", removal],
                ..Spec::default()
            },
            Spec::default(),
        );
        let wastes = named(&d, "Wastes").unwrap();
        let life = d.game.view(Audience::Omniscient).players[0].life;
        d.cast(P0, "Earthbending Student", &[], vec![]);
        resolve_targeting(&mut d, wastes);
        let c = d.game.chars(wastes).unwrap();
        use tcg_ir::CardType::{Creature, Land};
        assert!(c.types.contains(&Creature) && c.types.contains(&Land), "a land creature");
        assert!(c.has("haste"));
        assert_eq!((c.power, c.toughness), (Some(2), Some(2)), "0/0 with two counters");
        assert_eq!(d.game.view(Audience::Omniscient).players[0].life, life + 3, "whenever you earthbend");

        d.cast(P0, removal, &[TargetChoice::Object(wastes)], vec![]);
        d.pass_until(|g| g.stack_len() == 0);
        let back = named(&d, "Wastes").expect("returned");
        assert_ne!(back, wastes, "a new object");
        let c = d.game.chars(back).unwrap();
        assert!(!c.types.contains(&Creature) && c.types.contains(&Land), "{removal}: a land again");
        assert!(d.game.view(Audience::Omniscient).battlefield.iter().any(|x| x.id == back && x.tapped), "tapped");
        assert_eq!(counters(&d, back, "+1/+1"), 0);
    }
}

// ---- Power-up --------------------------------------------------------------------------------

fn on_battlefield_with(lands: Vec<&'static str>, permanent: &'static str) -> Driver {
    let mut b = lands;
    b.push(permanent);
    tcg_harness::scenario_with(vec![], Spec { battlefield: b, ..Spec::default() }, Spec::default())
}

/// Exhaust: activated only once by that object, this turn or any later one (not "each turn"); returned to
/// its owner's hand and cast again, it is a new object (400.7) that may activate it once more. "Whenever
/// you activate an exhaust ability" (`activates :exhaust`) triggers on it, not on another ability.
/// CR: 702.177a, 602.5b, 400.7
#[test]
fn exhaust_activated_only_once_by_that_object() {
    let src = r#"(card "Test Exhauster" (cost {0}) (types artifact)
  (activated (cost {0}) :exhaust (gain-life you 1))
  (activated (cost {0}) (lose-life you 1)))
(card "Test Watcher" (cost {0}) (types enchantment)
  (triggered (activates _ :by you :exhaust) (gain-life you 10)))
(card "Test Bounce" (cost {0}) (types instant)
  (spell (target t (permanents artifact)) (move t :to hand)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Test Exhauster", "Test Watcher"], hand: vec!["Test Bounce"], ..Spec::default() },
        Spec::default(),
    );
    let life = |d: &Driver| d.game.view(Audience::Omniscient).players[0].life;
    let x = named(&d, "Test Exhauster").unwrap();
    assert!(activatable(&d, x));
    activate_nth(&mut d, x, 0);
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(life(&d), 31, "1, and 10 from the watcher");
    // (The exhaust ability is no longer offered: the other one is the only one.)
    activate_nth(&mut d, x, 0);
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(life(&d), 30, "the other ability doesn't trigger it");
    let offered = |d: &Driver, o: ObjectId| {
        legal(d).iter().filter(|r| matches!(r, Response::Activate { source, .. } if *source == o)).count()
    };
    assert_eq!(offered(&d, x), 1, "the exhaust ability isn't offered again, only the other");
    d.cast(P0, "Test Bounce", &[TargetChoice::Object(x)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    d.cast(P0, "Test Exhauster", &[], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let again = named(&d, "Test Exhauster").unwrap();
    assert_ne!(again, x, "a new object");
    assert_eq!(offered(&d, again), 2, "a new object may activate it once more");

    // Not "each turn": two turns later it still can't (a new game, no cards in hand to discard).
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Test Exhauster"], ..Spec::default() },
        Spec::default(),
    );
    let x = named(&d, "Test Exhauster").unwrap();
    activate_nth(&mut d, x, 0);
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    d.pass_until(|g| g.turn_number() >= 3 && g.stack_len() == 0 && g.step().is_some_and(|s| s.is_main()));
    assert_eq!(named(&d, "Test Exhauster"), Some(x));
    assert_eq!(offered(&d, x), 1, "once, ever: only the other ability");
}

/// Manifest dread: of the top two cards, the one chosen is manifested (a face-down 2/2) and the other
/// goes to the graveyard; NAME is the manifested creature ("then put a +1/+1 counter on that creature");
/// "whenever you manifest dread" triggers once it is done. With one card in the library, that one is
/// manifested and nothing goes to the graveyard (701.62b: the trigger still happens).
/// CR: 701.62a, 701.62b, 701.40a
#[test]
fn manifest_dread_manifests_one_of_two() {
    let src = r#"(card "Test Dread" (cost {0}) (types sorcery)
  (spell (manifest-dread-as m) (put-counters m +1/+1 1)))
(card "Test Dread Watcher" (cost {0}) (types enchantment)
  (triggered (acts you :action manifest-dread) (gain-life you 3)))"#;
    for (library, graveyard) in [(vec!["Lightning Bolt", "Grizzly Bears"], 1usize), (vec!["Lightning Bolt"], 0)] {
        let mut d = tcg_harness::scenario_with_n(
            cards(src),
            vec![
                Spec {
                    battlefield: vec!["Test Dread Watcher"],
                    hand: vec!["Test Dread"],
                    library: Some(library.clone()),
                    ..Spec::default()
                },
                Spec::default(),
            ],
            Options { scenario: true, ..Options::default() },
        );
        d.pass_until(|g| g.step().is_some_and(|s| s.is_main()));
        d.cast(P0, "Test Dread", &[], vec![]);
        // Resolving: with two cards, the choice of the one to manifest (the Bolt).
        d.pass_until(|g| {
            g.stack_len() == 0 || g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::ChooseObject { .. }))
        });
        if d.game.pending().is_some_and(|p| matches!(p.kind, DecisionKind::ChooseObject { .. })) {
            let bolt = legal(&d)
                .into_iter()
                .find(|r| matches!(r, Response::Object(o) if d.game.chars(*o).is_some_and(|c| c.name == "Lightning Bolt")))
                .expect("the Bolt is offered");
            d.answer(bolt);
        }
        d.pass_until(|g| g.stack_len() == 0);
        let v = d.game.view(Audience::Omniscient);
        let manifested: Vec<_> = v.battlefield.iter().filter(|o| o.power.is_some()).collect();
        assert_eq!(manifested.len(), 1, "{library:?}: one manifested creature");
        assert_eq!(counters(&d, manifested[0].id, "+1/+1"), 1, "that creature got the counter");
        assert_eq!((manifested[0].power, manifested[0].toughness), (Some(3), Some(3)), "a 2/2 with a counter");
        assert_eq!(v.players[0].graveyard.len(), graveyard + 1, "{library:?}: the other card, and Test Dread");
        assert_eq!(v.players[0].life, 23, "the watcher triggered once");
    }
}

/// Incubate 2: an Incubator token, a noncreature artifact, enters with two +1/+1 counters; for {2} it
/// transforms into its back face, a Phyrexian artifact creature, 0/0 with the counters: a 2/2.
/// CR: 701.53a, 701.53b, 111.10i, 122.6, 701.27a
#[test]
fn incubate_creates_a_double_faced_token_with_counters() {
    use tcg_ir::CardType;
    let src = r#"(card "Test Incubate" (cost {0}) (types sorcery) (spell (incubate you 2)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Plains", "Plains"], hand: vec!["Test Incubate"], ..Spec::default() },
        Spec::default(),
    );
    d.cast(P0, "Test Incubate", &[], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let t = named(&d, "Incubator").expect("an Incubator token");
    assert_eq!(counters(&d, t, "+1/+1"), 2, "it entered with the counters");
    let c = d.game.chars(t).unwrap();
    assert!(c.is(CardType::Artifact) && !c.is(CardType::Creature), "a noncreature artifact");
    d.activate(t);
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let c = d.game.chars(t).unwrap();
    assert_eq!(c.name, "Phyrexian Token");
    assert!(c.is(CardType::Artifact) && c.is(CardType::Creature), "transformed: an artifact creature");
    assert_eq!((c.power, c.toughness), (Some(2), Some(2)), "0/0 with two +1/+1 counters");
}

/// Clash with an opponent: each reveals the top card of their library; you win with a higher mana value
/// (Craw Wurm, 6, against Grizzly Bears, 2; and lose with Memnite, 0). "If you win" reads the result;
/// "whenever you clash" triggers either way, "whenever you win a clash" only on a win, and both for the
/// opponent made to clash too (it clashes, and may win: the Bears beat the Memnite). Here both keep their
/// card on top.
/// CR: 701.30a, 701.30b, 701.30c, 701.30d
#[test]
fn clash_with_an_opponent() {
    let src = r#"(card "Test Clash" (cost {0}) (types sorcery) (spell (clash w you) (if w (draw you 1))))
(card "Test Clash Watcher" (cost {0}) (types enchantment)
  (triggered (acts you :action clash) (gain-life you 1))
  (triggered (acts you :action won-clash) (gain-life you 10)))"#;
    for (mine, won) in [("Craw Wurm", true), ("Memnite", false)] {
        let mut d = tcg_harness::scenario_with_n(
            cards(src),
            vec![
                Spec {
                    battlefield: vec!["Test Clash Watcher"],
                    hand: vec!["Test Clash"],
                    library: Some(vec!["Plains", mine]),
                    ..Spec::default()
                },
                Spec {
                    battlefield: vec!["Test Clash Watcher"],
                    library: Some(vec!["Plains", "Grizzly Bears"]),
                    ..Spec::default()
                },
            ],
            Options { scenario: true, ..Options::default() },
        );
        d.pass_until(|g| g.step().is_some_and(|s| s.is_main()));
        d.cast(P0, "Test Clash", &[], vec![]);
        // Resolving: each keeps the revealed card on top (no), the rest passes.
        for _ in 0..50 {
            match d.game.pending().map(|p| p.kind.clone()) {
                Some(DecisionKind::Priority) if d.game.stack_len() == 0 => break,
                Some(DecisionKind::Priority) => d.answer(Response::Pass),
                Some(_) if legal(&d).contains(&Response::Bool(false)) => d.answer(Response::Bool(false)),
                Some(_) => {
                    let r = legal(&d)[0].clone();
                    d.answer(r);
                }
                None => break,
            }
        }
        let v = d.game.view(Audience::Omniscient);
        assert_eq!(v.players[0].hand.len(), usize::from(won), "{mine}: drew a card only if it won");
        assert_eq!(v.players[0].life, if won { 31 } else { 21 }, "{mine}: the clash triggers");
        assert_eq!(v.players[0].library, if won { 1 } else { 2 }, "{mine}: kept on top (and drawn if won)");
        // 701.30b, 701.30d: the opponent clashes too, and wins with the Bears against the Memnite.
        assert_eq!(v.players[1].life, if won { 21 } else { 31 }, "{mine}: the opponent's clash triggers");
    }
}

/// Power-up: the turn the permanent enters, its cost is reduced by the permanent's mana cost; after
/// that it is the full cost; and it is activated only once, ever, by that object. Brave Brawler
/// ({1}{W}, power-up {4}{W}) cast with five Plains leaves three: {3} after the reduction, offered and
/// paid; two turns later, with five Plains again, not offered. On the battlefield since before this
/// turn, three Plains don't pay {4}{W}; five do.
/// CR: 702.193a, 702.193b, 118.7c
#[test]
fn power_up_once_and_cheaper_the_turn_it_enters() {
    let mut d = tcg_harness::scenario_with(
        vec![],
        Spec { battlefield: vec!["Plains"; 5], hand: vec!["Brave Brawler"], ..Spec::default() },
        Spec::default(),
    );
    d.cast(P0, "Brave Brawler", &[], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let b = named(&d, "Brave Brawler").unwrap();
    assert!(activatable(&d, b), "{{3}} with three Plains, the turn it entered");
    d.activate(b);
    d.pay(vec![]);
    assert!(d.game.paying().is_none(), "paid");
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(counters(&d, b, "+1/+1"), 2);
    assert_eq!(
        d.game.view(Audience::Omniscient).battlefield.iter().filter(|x| x.tapped).count(),
        5,
        "two for the creature, three for the reduced cost"
    );
    d.pass_until(|g| g.turn_number() >= 3 && g.stack_len() == 0);
    assert!(named(&d, "Brave Brawler") == Some(b));
    assert!(!activatable(&d, b), "only once");

    for (plains, offered) in [(3, false), (5, true)] {
        let d = on_battlefield_with(vec!["Plains"; plains], "Brave Brawler");
        let b = named(&d, "Brave Brawler").unwrap();
        assert_eq!(activatable(&d, b), offered, "{plains} Plains, not entered this turn");
    }
}

/// A hybrid symbol in the mana cost reduces a hybrid symbol of the cost (118.7e, 107.4e): Brawn
/// ({1}{G/U}, power-up {4}{G/U}) the turn it enters costs {3}, which three Islands pay.
/// CR: 702.193b, 118.7e
#[test]
fn power_up_reduced_by_a_hybrid_mana_cost() {
    let mut d = tcg_harness::scenario_with(
        vec![],
        Spec {
            battlefield: vec!["Forest", "Island", "Island", "Island", "Island"],
            hand: vec!["Brawn, Amadeus Cho"],
            ..Spec::default()
        },
        Spec::default(),
    );
    d.cast(P0, "Brawn, Amadeus Cho", &[], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let b = named(&d, "Brawn, Amadeus Cho").unwrap();
    assert!(activatable(&d, b));
    d.activate(b);
    d.pay(vec![]);
    assert!(d.game.paying().is_none(), "paid");
    d.pass_until(|g| g.stack_len() == 0);
    // A counter for each card in hand (the scenario's hand and the card drawn on entering).
    assert!(counters(&d, b, "+1/+1") >= 1);
}

// ---- Snow mana ({S}) -------------------------------------------------------------------------

fn snow_lands(snow: usize, plain: usize) -> Vec<&'static str> {
    let mut v = vec!["Chillerpillar"];
    v.extend(std::iter::repeat_n("Snow-Covered Island", snow));
    v.extend(std::iter::repeat_n("Island", plain));
    v
}

/// {S} is paid only with mana from a snow source, of any type; generic mana takes the rest:
/// Chillerpillar's {4}{S}{S} needs two snow lands among six, and is paid with them (whichever
/// mana is spent first), and then it is monstrous: two +1/+1 counters, flying.
/// CR: 107.4h, 106.3, 701.37a
#[test]
fn snow_symbols_take_mana_from_snow_sources() {
    for (snow, plain, offered) in [(2, 4, true), (1, 5, false), (6, 0, true), (2, 3, false)] {
        let d = tcg_harness::scenario_with(
            vec![],
            Spec { battlefield: snow_lands(snow, plain), ..Spec::default() },
            Spec::default(),
        );
        let c = named(&d, "Chillerpillar").unwrap();
        assert_eq!(activatable(&d, c), offered, "{snow} snow lands and {plain} Islands");
    }
    let mut d =
        tcg_harness::scenario_with(vec![], Spec { battlefield: snow_lands(2, 4), ..Spec::default() }, Spec::default());
    let c = named(&d, "Chillerpillar").unwrap();
    d.activate(c);
    d.pay(vec![]);
    assert!(d.game.paying().is_none(), "paid");
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(counters(&d, c, "+1/+1"), 2);
    assert!(d.game.chars(c).unwrap().has("flying"));
}

/// Cumulative upkeep {S}: each age counter asks one more {S}. With a snow land the first upkeep is
/// paid and the enchantment stays; with only an Island it can't be, and it is sacrificed.
/// CR: 702.24a, 107.4h
#[test]
fn cumulative_upkeep_in_snow_mana() {
    let src = r#"(card "Test Cold" (cost {0}) (types enchantment) (keyword cumulative-upkeep {S}))
(card "Test Blue Cold" (cost {0}) (types enchantment) (keyword cumulative-upkeep {U}))"#;
    for (card, land, stays) in
        [("Test Blue Cold", "Island", true), ("Test Cold", "Snow-Covered Island", true), ("Test Cold", "Island", false)]
    {
        let mut d = tcg_harness::scenario_with(
            cards(src),
            Spec { battlefield: vec![land], hand: vec![card], ..Spec::default() },
            Spec::default(),
        );
        d.cast(P0, card, &[], vec![]);
        d.pass_until(|g| g.stack_len() == 0);
        // Through P0's next upkeep (turn 3), paying what is asked when it can be paid.
        for _ in 0..3000 {
            let Some(p) = d.game.pending() else { break };
            if d.game.turn_number() >= 4 {
                break;
            }
            let l = legal(&d);
            let r = match &p.kind {
                DecisionKind::Priority => Response::Pass,
                DecisionKind::YesNo { .. } => Response::Bool(l.contains(&Response::Bool(true))),
                _ => l
                    .iter()
                    .find(|r| matches!(r, Response::PayPart(_) | Response::Spend(_)))
                    .or_else(|| l.iter().find(|r| matches!(r, Response::ActivateMana { .. })))
                    .cloned()
                    .unwrap_or_else(|| l[0].clone()),
            };
            d.answer(r);
        }
        assert_eq!(named(&d, card).is_some(), stays, "{card} with {land}");
        if stays {
            assert_eq!(counters(&d, named(&d, card).unwrap(), "age"), 1);
        }
        let _ = P0;
    }
}
