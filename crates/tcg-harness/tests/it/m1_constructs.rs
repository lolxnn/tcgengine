//! Phase M1 of the K9 plan: constructs built to measure what a construct costs; each test is the
//! construct's conformance check.

use tcg_harness::{Driver, P0, P1, P2, Spec, scenario, scenario_n};
use tcg_kernel::*;

#[allow(dead_code)]
fn legal(d: &Driver) -> Vec<Response> {
    let mut out = Vec::new();
    d.game.legal(&mut out);
    out
}

fn idle(d: &mut Driver) {
    d.pass_until(|g| g.stack_len() == 0 && matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Priority)));
}

fn pt(d: &Driver, id: ObjectId) -> (Option<i32>, Option<i32>) {
    let c = d.game.chars(id).unwrap();
    (c.power, c.toughness)
}

/// Prowess: a noncreature spell you cast gives +1/+1 until end of turn; a creature spell, or an
/// opponent's spell, doesn't.
/// CR: 702.108a
#[test]
fn prowess() {
    let mut d = scenario(
        Spec {
            battlefield: vec!["Stormchaser Mage", "Forest", "Forest", "Mountain", "Mountain"],
            hand: vec!["Shock", "Runeclaw Bear"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let mage = d.find(P0, "Stormchaser Mage", true);
    assert_eq!(pt(&d, mage), (Some(1), Some(3)));
    d.cast(P0, "Runeclaw Bear", &[], vec![]);
    idle(&mut d);
    assert_eq!(pt(&d, mage), (Some(1), Some(3)), "a creature spell doesn't trigger prowess");
    d.cast(P0, "Shock", &[TargetChoice::Player(P1)], vec![]);
    idle(&mut d);
    assert_eq!(pt(&d, mage), (Some(2), Some(4)), "a noncreature spell does");
    d.pass_until(|g| g.turn_number() == 2);
    assert_eq!(pt(&d, mage), (Some(1), Some(3)), "until end of turn");
}

/// Shadow: blocked only by creatures with shadow, and blocks only creatures with shadow.
/// CR: 702.28b
#[test]
fn shadow() {
    let mut d = scenario(
        Spec { battlefield: vec!["Dauthi Marauder", "Runeclaw Bear"], ..Spec::default() },
        Spec { battlefield: vec!["Siege Mastodon", "Dauthi Marauder"], ..Spec::default() },
    );
    let mine = d.find(P0, "Dauthi Marauder", true);
    let bear = d.find(P0, "Runeclaw Bear", true);
    let mastodon = d.find(P1, "Siege Mastodon", true);
    let theirs = d.find(P1, "Dauthi Marauder", true);
    d.pass_until(|g| matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Declare(DeclareKind::Attackers))));
    d.answer(Response::Attack { attacker: mine, defender: P1 });
    d.answer(Response::Attack { attacker: bear, defender: P1 });
    if legal(&d).contains(&Response::Done) {
        d.answer(Response::Done);
    }
    d.pass_until(|g| matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Declare(DeclareKind::Blockers))));
    let blocks: Vec<Response> = legal(&d).into_iter().filter(|r| matches!(r, Response::Block { .. })).collect();
    assert!(blocks.contains(&Response::Block { blocker: theirs, attacker: mine }), "shadow blocks shadow");
    assert!(!blocks.contains(&Response::Block { blocker: mastodon, attacker: mine }), "no shadow can't block shadow");
    assert!(!blocks.contains(&Response::Block { blocker: theirs, attacker: bear }), "shadow can't block no shadow");
    assert!(blocks.contains(&Response::Block { blocker: mastodon, attacker: bear }));
}

/// A static ability whose condition reads turn history (Foggy Swamp Hunters: "as long as you've
/// drawn two or more cards this turn") is evaluated while the projection is computed; turn history
/// must not compute the projection again (it recursed forever once a permanent had left the
/// battlefield that turn, found by the gate during M1).
/// CR: 608.2h, 611.3a
#[test]
fn turn_history_inside_a_static_condition() {
    let mut d = scenario(
        Spec {
            battlefield: [vec!["Foggy Swamp Hunters", "Runeclaw Bear", "Mountain"], vec!["Island"; 3]].concat(),
            hand: vec!["Shock", "Divination"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let foggy = d.find(P0, "Foggy Swamp Hunters", true);
    let bear = d.find(P0, "Runeclaw Bear", true);
    d.cast(P0, "Shock", &[TargetChoice::Object(bear)], vec![]);
    idle(&mut d);
    assert!(!d.game.chars(foggy).unwrap().has("lifelink"));
    d.cast(P0, "Divination", &[], vec![]);
    idle(&mut d);
    assert!(d.game.chars(foggy).unwrap().has("lifelink"), "two cards drawn this turn");
}

/// Devoid: colorless though its mana cost has colors, everywhere (a characteristic-defining
/// ability, applied before other color effects).
/// CR: 702.114a, 105.2c, 613.3
#[test]
fn devoid() {
    let d = scenario(
        Spec { battlefield: vec!["Dust Stalker"], hand: vec!["Dust Stalker"], ..Spec::default() },
        Spec::default(),
    );
    let on = d.find(P0, "Dust Stalker", true);
    assert_eq!(d.game.chars(on).unwrap().colors, 0, "colorless on the battlefield");
    let held = d.find(P0, "Dust Stalker", false);
    assert_eq!(d.game.chars(held).unwrap().colors, 0, "and in the hand (it functions everywhere)");
}

/// Cycling: from the hand, pay and discard the card itself to draw; not from the battlefield.
/// The discard is a discard (it goes to the graveyard as a discarded card).
/// CR: 702.29a, 602.1
#[test]
fn cycling() {
    let mut d = scenario(
        Spec {
            battlefield: vec!["Migrating Ketradon", "Forest", "Forest"],
            hand: vec!["Migrating Ketradon"],
            library: Some(vec!["Forest"; 30]),
            ..Spec::default()
        },
        Spec::default(),
    );
    let on = d.find(P0, "Migrating Ketradon", true);
    let held = d.find(P0, "Migrating Ketradon", false);
    idle(&mut d);
    assert!(
        !legal(&d).iter().any(|r| matches!(r, Response::Activate { source, .. } if *source == on)),
        "cycling doesn't function on the battlefield"
    );
    let view = |d: &Driver| d.game.view(Audience::Omniscient).players[0].clone();
    let hand = view(&d).hand.len();
    d.activate(held);
    d.pay(vec![Response::Object(held)]);
    idle(&mut d);
    assert_eq!(view(&d).hand.len(), hand, "one card discarded, one drawn");
    assert_eq!(view(&d).graveyard.len(), 1);
    assert!(
        d.game.log().iter().any(|e| e.env.cause == Cause::Cycle
            && matches!(e.env.event, Event::Move { from: Zone::Hand, to: Zone::Graveyard, .. })),
        "a discard (701.9a) that is cycling (702.29a): discard patterns accept it"
    );
}

fn kick(d: &mut Driver, yes: bool) {
    assert!(
        matches!(d.game.pending().map(|p| &p.kind), Some(DecisionKind::ChooseNumber { reason: Reason::Kicker, .. })),
        "the kicker question"
    );
    d.answer(Response::Number(u32::from(yes)));
}

/// Kicker: an optional additional cost asked as the spell is cast; a kicked permanent spell's
/// linked abilities see it (enters with a counter; an "if it was kicked" trigger), an unkicked
/// one doesn't, and the cost is added only when kicked.
/// CR: 702.33a, 702.33d, 702.33e, 601.2b, 601.2f
#[test]
fn kicker() {
    let mut d = scenario(
        Spec {
            battlefield: [vec!["Forest"; 6], vec!["Mountain", "Island", "Island", "Island"]].concat(),
            hand: vec!["Pincer Spider", "Pincer Spider", "Ghitu Amplifier"],
            ..Spec::default()
        },
        Spec { battlefield: vec!["Siege Mastodon"], ..Spec::default() },
    );
    let lands_untapped = |d: &Driver| {
        d.game
            .view(Audience::Omniscient)
            .battlefield
            .iter()
            .filter(|o| !o.tapped && d.game.chars(o.id).unwrap().is(tcg_ir::CardType::Land))
            .count()
    };
    let spiders: Vec<ObjectId> = {
        let v = d.game.view(Audience::Omniscient);
        v.players[0].hand.iter().filter(|o| d.game.chars(o.id).unwrap().name == "Pincer Spider").map(|o| o.id).collect()
    };
    // Kicked: {2}{G} + {3}, a +1/+1 counter.
    d.answer(Response::Cast(spiders[0]));
    kick(&mut d, true);
    d.pay(vec![]);
    idle(&mut d);
    assert_eq!(lands_untapped(&d), 4, "six lands paid");
    let kicked = d.find(P0, "Pincer Spider", true);
    assert_eq!(pt(&d, kicked), (Some(3), Some(4)), "entered with a +1/+1 counter");
    // Not kicked: only its mana cost, and its linked trigger doesn't fire.
    let ghitu = d.game.view(Audience::Omniscient).players[0]
        .hand
        .iter()
        .find(|o| d.game.chars(o.id).unwrap().name == "Ghitu Amplifier")
        .unwrap()
        .id;
    d.answer(Response::Cast(ghitu));
    kick(&mut d, false);
    d.pay(vec![]);
    idle(&mut d);
    let mastodon = d.find(P1, "Siege Mastodon", true);
    assert!(d.game.chars(mastodon).is_some(), "unkicked: no bounce");
    assert_eq!(lands_untapped(&d), 2, "only {{1}}{{R}} paid");
}

/// A kicked creature's "if it was kicked" trigger, and a kicked sorcery's kicked-only part.
/// CR: 702.33d, 702.33e, 603.4
#[test]
fn kicker_linked_abilities() {
    let mut d = scenario(
        Spec {
            battlefield: [vec!["Mountain", "Mountain"], vec!["Island"; 3]].concat(),
            hand: vec!["Ghitu Amplifier"],
            ..Spec::default()
        },
        Spec { battlefield: vec!["Siege Mastodon"], ..Spec::default() },
    );
    let mastodon = d.find(P1, "Siege Mastodon", true);
    let ghitu = d.find(P0, "Ghitu Amplifier", false);
    let hand = d.game.view(Audience::Omniscient).players[1].hand.len();
    d.answer(Response::Cast(ghitu));
    kick(&mut d, true);
    d.pay(vec![]);
    d.pass_until(|g| matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::ChooseTarget { .. })));
    d.answer(Response::Target(TargetChoice::Object(mastodon)));
    idle(&mut d);
    assert!(d.game.chars(mastodon).is_none(), "kicked: the Mastodon was returned");
    assert_eq!(d.game.view(Audience::Omniscient).players[1].hand.len(), hand + 1);
}

/// Affinity for artifacts: {1} less for each artifact you control (not an opponent's), never
/// below the colored part; a spell with two artifacts out costs two less.
/// CR: 702.41a, 601.2f
#[test]
fn affinity_for_artifacts() {
    let mut d = scenario(
        Spec {
            battlefield: [vec!["Scale of Chiss-Goria"; 2], vec!["Island"; 4]].concat(),
            hand: vec!["Into Thin Air"],
            ..Spec::default()
        },
        Spec { battlefield: vec!["Scale of Chiss-Goria"], ..Spec::default() },
    );
    let theirs = d.find(P1, "Scale of Chiss-Goria", true);
    let spell = d.find(P0, "Into Thin Air", false);
    d.cast(P0, "Into Thin Air", &[TargetChoice::Object(theirs)], vec![]);
    idle(&mut d);
    let untapped = d
        .game
        .view(Audience::Omniscient)
        .battlefield
        .iter()
        .filter(|o| !o.tapped && d.game.chars(o.id).unwrap().is(tcg_ir::CardType::Land))
        .count();
    assert_eq!(untapped, 0, "{{5}}{{U}} minus two: four lands");
    assert!(d.game.chars(theirs).is_none(), "the artifact was returned");
    let _ = spell;
}

fn pending(g: &Game, f: impl Fn(&DecisionKind) -> bool) -> bool {
    g.pending().is_some_and(|p| f(&p.kind))
}

/// A reflexive trigger ("when you do"): it triggers only if the action was taken, as it's created,
/// and its target is chosen as it is put on the stack (after the optional cost was paid).
/// CR: 603.12, 603.7, 603.3d
#[test]
fn reflexive_trigger() {
    for pay in [true, false] {
        let mut d = scenario(
            Spec {
                battlefield: vec!["Sylvia Tilly, Joy of Discovery", "Forest"],
                graveyard: vec!["Runeclaw Bear"],
                ..Spec::default()
            },
            Spec::default(),
        );
        let sylvia = d.find(P0, "Sylvia Tilly, Joy of Discovery", true);
        let bear = d.game.view(Audience::Omniscient).players[0].graveyard[0].id;
        d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::YesNo { .. })));
        d.answer(Response::Bool(pay));
        if pay {
            d.pay(vec![Response::Object(bear)]);
            d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::ChooseTarget { .. })));
            d.answer(Response::Target(TargetChoice::Object(sylvia)));
        }
        idle(&mut d);
        let exiled = d.game.view(Audience::Omniscient).players[0].graveyard.is_empty();
        assert_eq!(exiled, pay, "the graveyard card is exiled only when paid");
        let expected = if pay { (Some(3), Some(3)) } else { (Some(2), Some(2)) };
        assert_eq!(pt(&d, sylvia), expected, "a counter only when you do");
        assert!(
            !pending(&d.game, |k| matches!(k, DecisionKind::ChooseTarget { .. })),
            "no reflexive trigger when declined"
        );
    }
}

/// A reflexive trigger created by a dies trigger: "this creature's power" is its last known power,
/// and the target restriction uses it as the reflexive trigger is put on the stack.
/// CR: 603.12, 608.2h, 603.10a
#[test]
fn reflexive_trigger_after_dying() {
    let mut d = scenario(
        Spec {
            battlefield: vec!["Sandbender Scavengers", "Mountain"],
            graveyard: vec!["Llanowar Elves", "Runeclaw Bear"],
            hand: vec!["Shock"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let sb = d.find(P0, "Sandbender Scavengers", true);
    let gy = d.game.view(Audience::Omniscient).players[0].graveyard.clone();
    let name = |d: &Driver, o: ObjectId| d.game.chars(o).unwrap().name.clone();
    let elves = gy.iter().find(|o| name(&d, o.id) == "Llanowar Elves").unwrap().id;
    let bear = gy.iter().find(|o| name(&d, o.id) == "Runeclaw Bear").unwrap().id;
    d.cast(P0, "Shock", &[TargetChoice::Object(sb)], vec![]);
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::YesNo { .. })));
    d.answer(Response::Bool(true));
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::ChooseTarget { .. })));
    let mut targets = Vec::new();
    d.game.legal(&mut targets);
    assert!(targets.contains(&Response::Target(TargetChoice::Object(elves))), "mana value 1 <= power 1");
    assert!(!targets.contains(&Response::Target(TargetChoice::Object(bear))), "mana value 2 > power 1");
    d.answer(Response::Target(TargetChoice::Object(elves)));
    idle(&mut d);
    assert!(d.find(P0, "Llanowar Elves", true) != sb);
}

/// Ward: an opponent's spell targeting the permanent is countered unless its controller pays;
/// paying lets it resolve; your own spell doesn't trigger it. A granted ward (an Aura) works the
/// same.
/// CR: 702.21a, 118.12
#[test]
fn ward() {
    for pay in [false, true] {
        let mut d = scenario(
            Spec { battlefield: vec!["Malfunctioning Holodeck"], ..Spec::default() },
            Spec { battlefield: vec!["Mountain"; 4], hand: vec!["Shatter"], ..Spec::default() },
        );
        let holodeck = d.find(P0, "Malfunctioning Holodeck", true);
        d.pass_until(|g| g.pending().is_some_and(|p| p.decider == P1 && matches!(p.kind, DecisionKind::Priority)));
        d.cast(P1, "Shatter", &[TargetChoice::Object(holodeck)], vec![]);
        d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::YesNo { .. })));
        assert_eq!(d.game.pending().unwrap().decider, P1, "the spell's controller decides whether to pay");
        d.answer(Response::Bool(pay));
        if pay {
            d.pay(vec![]);
        }
        d.pass_until(|g| g.stack_len() == 0);
        assert_eq!(d.game.chars(holodeck).is_none(), pay, "destroyed only if ward was paid");
    }
}

/// Ward granted by an Aura (Hardlight Containment's "enchanted permanent has ward {1}"); the
/// controller's own spell doesn't trigger it.
/// CR: 702.21a, 613.1f
#[test]
fn ward_granted() {
    let mut d = scenario(
        Spec {
            battlefield: vec!["Scale of Chiss-Goria", "Plains", "Mountain", "Mountain"],
            hand: vec!["Hardlight Containment", "Shatter"],
            ..Spec::default()
        },
        Spec { battlefield: vec!["Mountain"; 3], hand: vec!["Shatter"], ..Spec::default() },
    );
    let scale = d.find(P0, "Scale of Chiss-Goria", true);
    d.cast(P0, "Hardlight Containment", &[TargetChoice::Object(scale)], vec![]);
    idle(&mut d);
    assert!(d.game.chars(scale).unwrap().has("ward"), "granted by the Aura");
    d.pass_until(|g| g.pending().is_some_and(|p| p.decider == P1 && matches!(p.kind, DecisionKind::Priority)));
    d.cast(P1, "Shatter", &[TargetChoice::Object(scale)], vec![]);
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::YesNo { .. })));
    assert_eq!(d.game.pending().unwrap().decider, P1);
    d.answer(Response::Bool(false));
    d.pass_until(|g| g.stack_len() == 0);
    assert!(d.game.chars(scale).is_some(), "countered: ward {{1}} unpaid");
    // The controller's own spell: no ward trigger, Shatter resolves.
    d.pass_until(|g| g.pending().is_some_and(|p| p.decider == P0 && matches!(p.kind, DecisionKind::Priority)));
    d.cast(P0, "Shatter", &[TargetChoice::Object(scale)], vec![]);
    d.pass_until(|g| g.stack_len() == 0 || pending(g, |k| matches!(k, DecisionKind::YesNo { .. })));
    assert!(!pending(&d.game, |k| matches!(k, DecisionKind::YesNo { .. })), "no ward for your own spell");
    assert!(d.game.chars(scale).is_none());
}

/// Convoke: a spell is castable with too few lands when creatures can pay; each creature tapped
/// pays one generic or one mana of its color; a green creature can't pay {W}.
/// CR: 702.51a, 702.51b, 601.2h
#[test]
fn convoke() {
    let mut d = scenario(
        Spec {
            battlefield: vec!["Plains", "Siege Mastodon", "Serra Angel", "Runeclaw Bear", "Runeclaw Bear"],
            hand: vec!["Meditation Puzzle"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let plains = d.find(P0, "Plains", true);
    let mastodon = d.find(P0, "Siege Mastodon", true);
    let angel = d.find(P0, "Serra Angel", true);
    let bears: Vec<ObjectId> = d
        .game
        .view(Audience::Omniscient)
        .battlefield
        .iter()
        .filter(|o| d.game.chars(o.id).unwrap().name == "Runeclaw Bear")
        .map(|o| o.id)
        .collect();
    let puzzle = d.find(P0, "Meditation Puzzle", false);
    assert!(legal(&d).contains(&Response::Cast(puzzle)), "one land and four creatures pay {{3}}{{W}}{{W}}");
    d.answer(Response::Cast(puzzle));
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::ManaAbilities)));
    d.tap_for_mana(plains, 0);
    if legal(&d).contains(&Response::Done) {
        d.answer(Response::Done);
    }
    d.answer(Response::Spend(0));
    let options = legal(&d);
    assert!(options.contains(&Response::Convoke { creature: mastodon, color: Some(0) }), "a white creature pays {{W}}");
    assert!(!options.contains(&Response::Convoke { creature: bears[0], color: Some(0) }), "a green one can't");
    assert!(options.contains(&Response::Convoke { creature: bears[0], color: None }), "but pays generic");
    d.answer(Response::Convoke { creature: mastodon, color: Some(0) });
    for &c in [angel, bears[0], bears[1]].iter() {
        d.answer(Response::Convoke { creature: c, color: None });
    }
    idle(&mut d);
    let v = d.game.view(Audience::Omniscient);
    assert_eq!(v.players[0].life, 28);
    assert!([mastodon, angel, bears[0], bears[1]].iter().all(|c| v.battlefield.iter().any(|o| o.id == *c && o.tapped)));
}

/// Hybrid mana: {U/R} is paid by blue or red (not green); a hybrid card has both colors; its
/// mana value counts each symbol once; an ability's hybrid cost is paid the same way.
/// CR: 107.4e, 202.2, 202.3f, 601.2h
#[test]
fn hybrid_mana() {
    for (lands, castable) in
        [(["Island", "Mountain"], true), (["Island", "Island"], true), (["Forest", "Island"], false)]
    {
        let mut d = scenario(
            Spec { battlefield: lands.to_vec(), hand: vec!["Frostburn Weird"], ..Spec::default() },
            Spec::default(),
        );
        let weird = d.find(P0, "Frostburn Weird", false);
        let c = d.game.chars(weird).unwrap();
        assert_eq!(c.colors, 0b01010, "blue and red");
        assert_eq!(c.mana_cost.unwrap().mana_value(), 2);
        assert_eq!(legal(&d).contains(&Response::Cast(weird)), castable, "{lands:?}");
        if castable {
            d.cast(P0, "Frostburn Weird", &[], vec![]);
            idle(&mut d);
            assert_eq!(d.game.view(Audience::Omniscient).battlefield.len(), 3, "it resolved");
        }
    }
    // The ability: {U/R} from a Mountain.
    let mut d = scenario(Spec { battlefield: vec!["Frostburn Weird", "Mountain"], ..Spec::default() }, Spec::default());
    let weird = d.find(P0, "Frostburn Weird", true);
    d.activate(weird);
    d.pay(vec![]);
    idle(&mut d);
    assert_eq!(pt(&d, weird), (Some(2), Some(3)));
}

/// Which hybrid symbol a mana pays is a matching, never a greedy guess: for {1}{W/B}, white
/// spent first and green second still pays it (a greedy payer putting white toward {1} would
/// strand the green, which can't pay {W/B}); two Forests can't pay it at all.
/// CR: 107.4e, 601.2h
#[test]
fn hybrid_payment_is_a_matching() {
    let d = scenario(
        Spec { battlefield: vec!["Warden of the First Tree", "Forest", "Forest"], ..Spec::default() },
        Spec::default(),
    );
    let warden = d.find(P0, "Warden of the First Tree", true);
    assert!(!legal(&d).iter().any(|r| matches!(r, Response::Activate { source, .. } if *source == warden)));
    let mut d = scenario(
        Spec { battlefield: vec!["Warden of the First Tree", "Plains", "Forest"], ..Spec::default() },
        Spec::default(),
    );
    let warden = d.find(P0, "Warden of the First Tree", true);
    let plains = d.find(P0, "Plains", true);
    let forest = d.find(P0, "Forest", true);
    let first = legal(&d)
        .into_iter()
        .find(|r| matches!(r, Response::Activate { source, .. } if *source == warden))
        .expect("{1}{W/B} is payable");
    d.answer(first);
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::ManaAbilities)));
    d.tap_for_mana(plains, 0);
    d.tap_for_mana(forest, 4);
    if legal(&d).contains(&Response::Done) {
        d.answer(Response::Done);
    }
    d.answer(Response::Spend(0));
    assert!(legal(&d).contains(&Response::Spend(4)), "green still fits: white can take {{W/B}}");
    d.answer(Response::Spend(4));
    assert!(d.game.paying().is_none(), "paid");
    idle(&mut d);
    assert_eq!(pt(&d, warden), (Some(3), Some(3)));
}

/// The monarch: becoming it; the inherent end-step draw (the monarch's own end step only); combat
/// damage to the monarch makes the creature's controller the monarch; one monarch at a time.
/// CR: 726.1, 726.2, 726.3
#[test]
fn monarch() {
    let mut d = scenario(
        Spec { battlefield: vec!["Swamp"; 6], hand: vec!["Feast of Succession"], ..Spec::default() },
        Spec { battlefield: vec!["Siege Mastodon"], ..Spec::default() },
    );
    d.cast(P0, "Feast of Succession", &[], vec![]);
    idle(&mut d);
    assert_eq!(d.game.monarch(), Some(P0));
    let hand = |d: &Driver, p: usize| d.game.view(Audience::Omniscient).players[p].hand.len();
    let before = hand(&d, 0);
    d.pass_until(|g| g.step() == Some(Step::Cleanup) || g.turn_number() == 2);
    assert_eq!(hand(&d, 0), before + 1, "the monarch draws at their end step");
    // P1's turn: no draw for P0 at P1's end step; the Mastodon attacks the monarch.
    let mastodon = d.find(P1, "Siege Mastodon", true);
    d.pass_until(|g| {
        g.turn_number() == 2
            && matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Declare(DeclareKind::Attackers)))
    });
    d.answer(Response::Attack { attacker: mastodon, defender: P0 });
    if legal(&d).contains(&Response::Done) {
        d.answer(Response::Done);
    }
    d.pass_until(|g| g.step() == Some(Step::EndOfCombat) || g.turn_number() == 3);
    assert_eq!(d.game.monarch(), Some(P1), "combat damage to the monarch took it");
    let from = d.game.log().len();
    d.pass_until(|g| g.turn_number() == 3);
    let draws = |p: PlayerId| {
        d.game.log()[from..].iter().filter(|e| matches!(e.env.event, Event::Draw { player, .. } if player == p)).count()
    };
    assert_eq!(draws(P1), 1, "the new monarch draws at their end step");
    assert_eq!(draws(P0), 0, "no draw for the former monarch at another player's end step");
}

/// When the monarch leaves the game, the active player becomes the monarch; if the active player
/// is the one leaving, the next player in turn order does.
/// CR: 726.4, 800.4a
#[test]
fn monarch_leaves_the_game() {
    // The active player (P0) is the monarch and concedes: the next player in turn order.
    let side = || Spec { battlefield: vec!["Swamp"; 6], hand: vec!["Feast of Succession"], ..Spec::default() };
    let mut d = scenario_n(vec![side(), Spec::default(), Spec::default()], Options::default());
    d.cast(P0, "Feast of Succession", &[], vec![]);
    idle(&mut d);
    assert_eq!(d.game.monarch(), Some(P0));
    d.game.concede(P0).unwrap();
    assert_eq!(d.game.monarch(), Some(P1), "the active player left: the next in turn order");
    // Another player (P2) is the monarch and concedes during P0's turn: the active player.
    let mut d = scenario_n(vec![Spec::default(), Spec::default(), side()], Options::default());
    d.pass_until(|g| {
        g.active_player() == P2
            && g.step() == Some(Step::PrecombatMain)
            && g.pending().is_some_and(|p| p.decider == P2 && matches!(p.kind, DecisionKind::Priority))
    });
    d.cast(P2, "Feast of Succession", &[], vec![]);
    d.pass_until(|g| g.stack_len() == 0 && g.monarch().is_some());
    assert_eq!(d.game.monarch(), Some(P2));
    d.pass_until(|g| g.active_player() == P0);
    d.game.concede(P2).unwrap();
    assert_eq!(d.game.monarch(), Some(P0), "the active player becomes the monarch");
}

/// Court of Ambition: it makes you the monarch; at your upkeep, as the monarch, each opponent
/// loses 6 life unless they discard two cards.
/// CR: 726.1, 118.12
#[test]
fn court_of_ambition() {
    let mut d = scenario(
        Spec { battlefield: vec!["Swamp"; 4], hand: vec!["Court of Ambition"], ..Spec::default() },
        Spec::default(),
    );
    d.cast(P0, "Court of Ambition", &[], vec![]);
    idle(&mut d);
    assert_eq!(d.game.monarch(), Some(P0));
    d.pass_until(|g| g.turn_number() == 3 && pending(g, |k| matches!(k, DecisionKind::YesNo { .. })));
    assert_eq!(d.game.pending().unwrap().decider, P1, "the opponent chooses whether to discard");
    d.answer(Response::Bool(false));
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(d.game.view(Audience::Omniscient).players[1].life, 14, "six, as the monarch");
}

/// Cycling with a hybrid cost (a keyword's mana parameter holding {R/G}): a Forest pays it, an
/// Island can't.
/// CR: 702.29a, 107.4e
#[test]
fn cycling_with_a_hybrid_cost() {
    for (land, ok) in [("Forest", true), ("Island", false)] {
        let mut d = scenario(
            Spec { battlefield: vec![land], hand: vec!["Deadshot Minotaur"], ..Spec::default() },
            Spec::default(),
        );
        let held = d.find(P0, "Deadshot Minotaur", false);
        let offered = legal(&d).iter().any(|r| matches!(r, Response::Activate { source, .. } if *source == held));
        assert_eq!(offered, ok, "{land}");
        if ok {
            d.activate(held);
            d.pay(vec![Response::Object(held)]);
            idle(&mut d);
            assert_eq!(d.game.view(Audience::Omniscient).players[0].graveyard.len(), 1);
        }
    }
}

fn lore(d: &Driver, id: ObjectId) -> u32 {
    let v = d.game.view(Audience::Omniscient);
    v.battlefield
        .iter()
        .find(|o| o.id == id)
        .map_or(0, |o| o.counters.iter().find(|(k, _)| k == "lore").map_or(0, |c| c.1))
}

fn knights(d: &Driver) -> Vec<ObjectId> {
    let v = d.game.view(Audience::Omniscient);
    v.battlefield
        .iter()
        .filter(|o| o.token && d.game.chars(o.id).is_some_and(|c| c.subtypes.iter().any(|s| s == "knight")))
        .map(|o| o.id)
        .collect()
}

/// A Saga enters with a lore counter (chapter I triggers); its controller adds one as each of
/// their precombat main phases begins (chapters II and III); after the final chapter ability has
/// left the stack, it is sacrificed, not before.
/// CR: 715.2b, 715.2c, 715.2d, 715.3a, 715.3c, 704.5s, 715.4
#[test]
fn saga() {
    let mut d = scenario(
        Spec { battlefield: vec!["Plains"; 3], hand: vec!["History of Benalia"], ..Spec::default() },
        Spec::default(),
    );
    d.cast(P0, "History of Benalia", &[], vec![]);
    idle(&mut d);
    let saga = d.find(P0, "History of Benalia", true);
    assert_eq!(lore(&d, saga), 1, "715.3a: enters with a lore counter");
    assert_eq!(knights(&d).len(), 1, "chapter I");
    // P1's precombat main phase: not P0's Saga.
    d.pass_until(|g| g.turn_number() == 2 && g.step() == Some(Step::PostcombatMain));
    assert_eq!(lore(&d, saga), 1, "only its controller's precombat main phase");
    d.pass_until(|g| g.turn_number() == 3 && g.step() == Some(Step::PrecombatMain));
    idle(&mut d);
    assert_eq!(lore(&d, saga), 2, "715.3c");
    assert_eq!(knights(&d).len(), 2, "chapter II, and chapter I didn't trigger again");
    d.pass_until(|g| g.turn_number() == 5 && g.step() == Some(Step::PrecombatMain) && g.stack_len() == 1);
    assert_eq!(lore(&d, saga), 3);
    assert!(d.game.battlefield().contains(&saga), "704.5s: not while its chapter ability is on the stack");
    idle(&mut d);
    assert!(!d.game.battlefield().contains(&saga), "704.5s: sacrificed after the final chapter");
    for k in knights(&d) {
        assert_eq!(pt(&d, k), (Some(4), Some(3)), "chapter III");
    }
    let v = d.game.view(Audience::Omniscient);
    let names: Vec<String> = v.players[0].graveyard.iter().map(|o| d.game.chars(o.id).unwrap().name.clone()).collect();
    assert!(names.iter().any(|n| n == "History of Benalia"), "{names:?}");
}

/// A Saga that is the back face of a transforming card, with one chapter ability for two chapters
/// ("II, III"): the abilities on the stack are the back face's, so while chapter III's is there
/// the Saga isn't sacrificed; after it resolves, it is.
/// CR: 704.5s, 715.4, 715.2c, 712.6d, 712.11a
#[test]
fn saga_back_face_waits_for_its_final_chapter() {
    let prelude = tcg_lang::load_prelude(&std::fs::read_to_string("../../cards/prelude.card").unwrap()).unwrap();
    let src = r#"(card "Test Front"
  (cost {W})
  (types creature)
  (pt 1 1)
  (activated (cost {0}) :sorcery
    (as e (exile this))
    (move e :to battlefield :transformed :under (owner-of this)))
  (back-face "Test Back Saga"
    (types enchantment creature)
    (subtypes saga)
    (pt 2 2)
    (chapter 1 (gain-life you 1))
    (chapter 2 3 (gain-life you 10))))"#;
    let cards = tcg_lang::compile_source(src, &prelude).unwrap();
    let mut d =
        tcg_harness::scenario_with(cards, Spec { battlefield: vec!["Test Front"], ..Spec::default() }, Spec::default());
    let life = |d: &Driver| d.game.view(Audience::Omniscient).players[0].life;
    let front = d.find(P0, "Test Front", true);
    d.activate(front);
    d.pay(vec![]);
    idle(&mut d);
    let saga = d.find(P0, "Test Front", true);
    assert_eq!(d.game.chars(saga).unwrap().name, "Test Back Saga", "returned transformed");
    assert_eq!((lore(&d, saga), life(&d)), (1, 21), "chapter I");
    d.pass_until(|g| g.turn_number() == 3 && g.step() == Some(Step::PrecombatMain));
    idle(&mut d);
    assert_eq!((lore(&d, saga), life(&d)), (2, 31), "chapter II");
    d.pass_until(|g| g.turn_number() == 5 && g.step() == Some(Step::PrecombatMain) && g.stack_len() == 1);
    assert_eq!(lore(&d, saga), 3);
    assert!(d.game.battlefield().contains(&saga), "704.5s: not while its chapter III ability is on the stack");
    idle(&mut d);
    assert_eq!(life(&d), 41, "chapter III");
    assert!(!d.game.battlefield().contains(&saga), "704.5s: sacrificed after the final chapter");
}

/// 715.2b: a chapter ability triggers when the lore counters put on in one event take the number
/// from below N to at least N; two counters at once trigger both chapters they cross, and a
/// chapter already passed doesn't trigger again. The condition is about the event: it isn't an
/// intervening "if" rechecked as the ability resolves.
/// CR: 715.2b, 603.4
#[test]
fn chapter_crossing() {
    let prelude = tcg_lang::load_prelude(&std::fs::read_to_string("../../cards/prelude.card").unwrap()).unwrap();
    let src = r#"(card "Test Saga"
  (cost {W})
  (types enchantment)
  (subtypes saga)
  (chapter 1 (gain-life you 1))
  (chapter 2 (gain-life you 10))
  (chapter 3 (gain-life you 100))
  (chapter 4 (gain-life you 1000)))
(card "Two Lore"
  (cost {W})
  (types instant)
  (spell (target t (permanents (subtype saga))) (put-counters t lore 2)))"#;
    let cards = tcg_lang::compile_source(src, &prelude).unwrap();
    let mut d = tcg_harness::scenario_with(
        cards,
        Spec { battlefield: vec!["Plains"; 2], hand: vec!["Test Saga", "Two Lore"], ..Spec::default() },
        Spec::default(),
    );
    let life = |d: &Driver| d.game.view(Audience::Omniscient).players[0].life;
    d.cast(P0, "Test Saga", &[], vec![]);
    idle(&mut d);
    assert_eq!(life(&d), 21, "chapter I");
    let saga = d.find(P0, "Test Saga", true);
    d.cast(P0, "Two Lore", &[TargetChoice::Object(saga)], vec![]);
    idle(&mut d);
    assert_eq!(lore(&d, saga), 3);
    assert_eq!(life(&d), 131, "1 -> 3 crosses II and III, not I");
    assert!(d.game.battlefield().contains(&saga), "the final chapter is IV");
}

/// 715.2c: "{rN1}, {rN2}" is two chapter abilities; a card without chapters is no Saga to the
/// compiler.
/// CR: 715.2c
#[test]
fn chapter_form() {
    let prelude = tcg_lang::load_prelude(&std::fs::read_to_string("../../cards/prelude.card").unwrap()).unwrap();
    let ok = tcg_lang::compile_source(
        r#"(card "S" (cost {W}) (types enchantment) (subtypes saga) (chapter 1 2 (gain-life you 1)) (chapter 3 (gain-life you 2)))"#,
        &prelude,
    )
    .unwrap();
    // Three chapter abilities and the intrinsic lore-counter replacement (715.3a).
    assert_eq!(ok[0].abilities.len(), 4);
    for bad in [
        r#"(card "S" (types enchantment) (chapter (gain-life you 1)))"#,
        r#"(card "S" (types enchantment) (chapter 1))"#,
    ] {
        assert!(tcg_lang::compile_source(bad, &prelude).is_err(), "{bad}");
    }
}

/// A "counters are put on" trigger (found by the saga construct: no trigger pattern matched
/// `PutCounters` events, so these abilities compiled and never triggered). Generous Pup: once
/// each turn, one or more +1/+1 counters put on it put one on each other creature you control.
/// CR: 122.6, 603.2
#[test]
fn counters_put_trigger() {
    let mut d = scenario(
        Spec {
            battlefield: vec!["Generous Pup", "Runeclaw Bear", "Forest", "Forest"],
            hand: vec!["Travel Preparations"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let pup = d.find(P0, "Generous Pup", true);
    let bear = d.find(P0, "Runeclaw Bear", true);
    d.cast(P0, "Travel Preparations", &[TargetChoice::Object(pup), TargetChoice::Object(bear)], vec![]);
    idle(&mut d);
    assert_eq!(pt(&d, pup), (Some(3), Some(3)));
    assert_eq!(pt(&d, bear), (Some(4), Some(4)), "the spell's counter and the Pup's trigger's");
}

/// The Sea Devils: a Saga whose final chapter creates a delayed triggered ability with a target
/// (chosen as it is put on the stack). Two Salamanders deal combat damage to a player; each
/// trigger deals that much damage to a creature that player controls.
/// CR: 715.2b, 603.7, 603.3d
#[test]
fn delayed_trigger_with_a_target() {
    let mut d = scenario(
        Spec { battlefield: vec!["Forest"; 3], hand: vec!["The Sea Devils"], ..Spec::default() },
        Spec { battlefield: vec!["Siege Mastodon"], ..Spec::default() },
    );
    let mastodon = d.find(P1, "Siege Mastodon", true);
    d.cast(P0, "The Sea Devils", &[], vec![]);
    idle(&mut d);
    d.pass_until(|g| {
        g.turn_number() == 5
            && matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Declare(DeclareKind::Attackers)))
    });
    let salamanders: Vec<ObjectId> = d
        .game
        .battlefield()
        .iter()
        .copied()
        .filter(|&o| d.game.chars(o).is_some_and(|c| c.subtypes.iter().any(|s| s == "salamander")))
        .collect();
    assert_eq!(salamanders.len(), 2, "chapters I and II");
    for &s in &salamanders {
        d.answer(Response::Attack { attacker: s, defender: P1 });
    }
    if legal(&d).contains(&Response::Done) {
        d.answer(Response::Done);
    }
    let mut chosen = 0;
    for _ in 0..50 {
        d.pass_until(|g| {
            g.step() == Some(Step::EndOfCombat)
                || g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::ChooseTarget { .. }))
        });
        if d.game.step() == Some(Step::EndOfCombat) {
            break;
        }
        assert!(legal(&d).contains(&Response::Target(TargetChoice::Object(mastodon))));
        d.answer(Response::Target(TargetChoice::Object(mastodon)));
        chosen += 1;
    }
    // The only legal target may be chosen without asking.
    assert!(chosen == 0 || chosen == 2, "{chosen}");
    d.pass_until(|g| g.stack_len() == 0 && g.step() == Some(Step::EndOfCombat));
    let v = d.game.view(Audience::Omniscient);
    assert_eq!(v.players[1].life, 16, "two Salamanders connected");
    assert_eq!(v.battlefield.iter().find(|o| o.id == mastodon).map(|o| o.damage), Some(4));
}

/// A triggered ability's target set may name what its pattern bound: Blind Zealot's "target
/// creature that player controls". The candidates were computed without the bindings, so the
/// ability never had a target and was removed (found by The Sea Devils, M1).
/// CR: 603.3d, 601.2c
#[test]
fn target_set_reads_the_trigger_bindings() {
    let mut d = scenario(
        Spec { battlefield: vec!["Blind Zealot"], ..Spec::default() },
        Spec { battlefield: vec!["Siege Mastodon"], ..Spec::default() },
    );
    let zealot = d.find(P0, "Blind Zealot", true);
    let mastodon = d.find(P1, "Siege Mastodon", true);
    d.pass_until(|g| matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Declare(DeclareKind::Attackers))));
    d.answer(Response::Attack { attacker: zealot, defender: P1 });
    if legal(&d).contains(&Response::Done) {
        d.answer(Response::Done);
    }
    for _ in 0..20 {
        d.pass_until(|g| {
            g.step() == Some(Step::EndOfCombat)
                || g.pending().is_some_and(|p| !matches!(p.kind, DecisionKind::Priority | DecisionKind::Declare(_)))
        });
        if d.game.step() == Some(Step::EndOfCombat) {
            break;
        }
        let r = legal(&d);
        let pick = [
            Response::Target(TargetChoice::Object(mastodon)),
            Response::Bool(true),
            Response::Object(zealot),
            Response::PayPart(0),
        ]
        .into_iter()
        .find(|x| r.contains(x))
        .unwrap_or_else(|| panic!("{:?} {r:?}", d.pending()));
        d.answer(pick);
    }
    assert!(!d.game.battlefield().contains(&mastodon), "destroyed");
    assert!(!d.game.battlefield().contains(&zealot), "sacrificed");
}

/// Affinity for [text] with a predicate parameter: Argivian Phalanx ({5}{W}, affinity for
/// creatures) costs {1} less for each creature its caster controls, and an opponent's creatures
/// don't count.
/// CR: 702.41a
#[test]
fn affinity_for_a_predicate() {
    let mut d = scenario(
        Spec {
            battlefield: [vec!["Runeclaw Bear"; 3], vec!["Plains"; 3]].concat(),
            hand: vec!["Argivian Phalanx"],
            ..Spec::default()
        },
        Spec { battlefield: vec!["Runeclaw Bear"; 2], ..Spec::default() },
    );
    d.cast(P0, "Argivian Phalanx", &[], vec![]);
    idle(&mut d);
    d.find(P0, "Argivian Phalanx", true);
    let untapped = d
        .game
        .view(Audience::Omniscient)
        .battlefield
        .iter()
        .filter(|o| !o.tapped && d.game.chars(o.id).unwrap().is(tcg_ir::CardType::Land))
        .count();
    assert_eq!(untapped, 0, "{{5}}{{W}} minus three: three lands");
}

/// Typecycling with a predicate parameter: Swampcycling {2} searches for a Swamp card (any
/// card with that subtype), reveals it and puts it into the hand; it is a discard, from the hand.
/// CR: 702.29e, 702.29a
#[test]
fn typecycling() {
    let mut d = scenario(
        Spec {
            battlefield: vec!["Forest", "Forest"],
            hand: vec!["Twisted Abomination"],
            library: Some([vec!["Forest"; 20], vec!["Swamp"]].concat()),
            ..Spec::default()
        },
        Spec::default(),
    );
    let held = d.find(P0, "Twisted Abomination", false);
    let view = |d: &Driver| d.game.view(Audience::Omniscient).players[0].clone();
    let swamps = |d: &Driver| {
        view(d)
            .hand
            .iter()
            .filter(|o| d.game.chars(o.id).is_some_and(|c| c.subtypes.iter().any(|s| s == "swamp")))
            .count()
    };
    assert_eq!(swamps(&d), 0);
    d.activate(held);
    d.pay(vec![Response::Object(held)]);
    // The search (701.23): the only Swamp is offered and chosen.
    for _ in 0..10 {
        d.pass_until(|g| {
            g.stack_len() == 0 && matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Priority))
                || g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::ChooseObject { .. }))
        });
        let DecisionKind::ChooseObject { from, .. } = d.pending() else { break };
        assert_eq!(from.len(), 1, "only Swamp cards are found");
        d.answer(Response::Object(from[0]));
    }
    assert_eq!(swamps(&d), 1, "the Swamp was found");
    assert_eq!(view(&d).graveyard.len(), 1);
}

/// Ward with a cost other than mana, as a cost parameter: the cost is written as its payer
/// pays it. Sunset Saboteur's "Ward—Discard a card": the player whose spell targets it discards
/// from their own hand, not the ward's controller; with nothing to discard, it can't be paid.
/// Sire of Seven Deaths' "Ward—Pay 7 life": the payer's life.
/// CR: 702.21a, 118.12, 119.4
#[test]
fn ward_with_a_cost() {
    // Discard: P1 pays from P1's hand.
    let mut d = scenario(
        Spec { battlefield: vec!["Sunset Saboteur"], hand: vec!["Runeclaw Bear"], ..Spec::default() },
        Spec { battlefield: vec!["Mountain"], hand: vec!["Shock", "Runeclaw Bear"], ..Spec::default() },
    );
    let saboteur = d.find(P0, "Sunset Saboteur", true);
    let theirs = d.find(P1, "Runeclaw Bear", false);
    d.pass_until(|g| g.pending().is_some_and(|p| p.decider == P1 && matches!(p.kind, DecisionKind::Priority)));
    let hands = |d: &Driver| {
        let v = d.game.view(Audience::Omniscient);
        (v.players[0].hand.len(), v.players[1].hand.len())
    };
    let before = hands(&d);
    d.cast(P1, "Shock", &[TargetChoice::Object(saboteur)], vec![]);
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::YesNo { .. })));
    assert_eq!(d.game.pending().unwrap().decider, P1);
    d.answer(Response::Bool(true));
    d.pay(vec![Response::Object(theirs)]);
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(hands(&d), (before.0, before.1 - 2), "P1 cast Shock and discarded; P0 discarded nothing");
    assert!(
        d.game.view(Audience::Omniscient).players[1].graveyard.iter().any(|o| o.id == theirs)
            || d.game.log().iter().any(|e| e.env.cause == Cause::DiscardCost
                && matches!(e.env.event, Event::Move { object, .. } if object == theirs)),
        "the Bear was discarded"
    );
    assert!(d.game.chars(saboteur).is_none(), "paid: Shock resolved");

    // Vein Ripper's "Ward—Sacrifice a creature" against a player with no creature: it can't be
    // paid, so it isn't offered, and Shock is countered; the ward's controller's creatures
    // aren't the payer's.
    let mut d = scenario(
        Spec { battlefield: vec!["Vein Ripper", "Runeclaw Bear"], ..Spec::default() },
        Spec { battlefield: vec!["Mountain"], hand: vec!["Shock"], ..Spec::default() },
    );
    let ripper = d.find(P0, "Vein Ripper", true);
    let bear = d.find(P0, "Runeclaw Bear", true);
    d.pass_until(|g| g.pending().is_some_and(|p| p.decider == P1 && matches!(p.kind, DecisionKind::Priority)));
    d.cast(P1, "Shock", &[TargetChoice::Object(ripper)], vec![]);
    for _ in 0..20 {
        d.pass_until(|g| g.stack_len() == 0 || pending(g, |k| matches!(k, DecisionKind::YesNo { .. })));
        if d.game.stack_len() == 0 {
            break;
        }
        assert!(!legal(&d).contains(&Response::Bool(true)), "an unpayable cost isn't offered");
        d.answer(Response::Bool(false));
    }
    let v = d.game.view(Audience::Omniscient);
    assert_eq!(v.battlefield.iter().find(|o| o.id == ripper).map(|o| o.damage), Some(0), "countered");
    assert!(d.game.battlefield().contains(&bear), "nothing sacrificed for P1");

    // Pay life: the payer's.
    let mut d = scenario(
        Spec { battlefield: vec!["Sire of Seven Deaths"], ..Spec::default() },
        Spec { battlefield: vec!["Mountain"], hand: vec!["Shock"], ..Spec::default() },
    );
    let sire = d.find(P0, "Sire of Seven Deaths", true);
    d.pass_until(|g| g.pending().is_some_and(|p| p.decider == P1 && matches!(p.kind, DecisionKind::Priority)));
    d.cast(P1, "Shock", &[TargetChoice::Object(sire)], vec![]);
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::YesNo { .. })));
    d.answer(Response::Bool(true));
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let v = d.game.view(Audience::Omniscient);
    assert_eq!((v.players[0].life, v.players[1].life), (20, 13), "the payer paid 7 life");
    assert_eq!(v.battlefield.iter().find(|o| o.id == sire).map(|o| o.damage), Some(2), "Shock resolved");
}

/// Crew N: tap any number of other untapped creatures you control with total power N or more;
/// the Vehicle becomes an artifact creature until end of turn. Creatures that entered this turn
/// can crew (it isn't {T}). Not enough power: the ability isn't offered. The Vehicle isn't a
/// creature before (no power for combat, 301.7a) and stops being one at end of turn.
/// CR: 702.122a, 301.7a, 301.7b, 302.6
#[test]
fn crew() {
    let mut d = scenario(
        Spec { battlefield: vec!["Cultivator's Caravan", "Runeclaw Bear"], hand: vec!["Memnite"], ..Spec::default() },
        Spec::default(),
    );
    let caravan = d.find(P0, "Cultivator's Caravan", true);
    let bear = d.find(P0, "Runeclaw Bear", true);
    let is_creature = |d: &Driver| d.game.chars(caravan).unwrap().is(tcg_ir::CardType::Creature);
    let crew_offered =
        |d: &Driver| legal(d).iter().any(|r| matches!(r, Response::Activate { source, .. } if *source == caravan));
    assert!(!is_creature(&d));
    assert!(!crew_offered(&d), "the Bear's 2 power isn't 3");
    // Memnite (summoning sick) adds 1: 3 in all.
    d.cast(P0, "Memnite", &[], vec![]);
    idle(&mut d);
    let elves = d.find(P0, "Memnite", true);
    assert!(crew_offered(&d), "2 + 1 power, and a summoning-sick creature can crew");
    d.activate(caravan);
    d.pay(vec![Response::Object(bear), Response::Object(elves)]);
    idle(&mut d);
    assert!(is_creature(&d), "an artifact creature");
    assert_eq!(pt(&d, caravan), (Some(5), Some(5)), "its printed power and toughness (301.7b)");
    let tapped = |d: &Driver, o| d.game.view(Audience::Omniscient).battlefield.iter().any(|x| x.id == o && x.tapped);
    assert!(tapped(&d, bear) && tapped(&d, elves));
    d.pass_until(|g| g.turn_number() == 2);
    assert!(!is_creature(&d), "until end of turn");
}

/// Crewed, a permanent that isn't an artifact becomes an artifact creature.
/// CR: 702.122a, 205.1b
#[test]
fn crew_makes_an_artifact_creature() {
    let src = r#"(card "Test Wagon" (cost {0}) (types enchantment) (pt 1 1) (keyword crew 1))"#;
    let root = tcg_harness::repo_root();
    let prelude = std::fs::read_to_string(root.join("cards/prelude.card")).unwrap();
    let prelude = tcg_lang::load_prelude(&prelude).unwrap();
    let mut d = tcg_harness::scenario_with(
        tcg_lang::compile_source(src, &prelude).unwrap(),
        Spec { battlefield: vec!["Test Wagon", "Runeclaw Bear"], ..Spec::default() },
        Spec::default(),
    );
    let wagon = d.find(P0, "Test Wagon", true);
    let bear = d.find(P0, "Runeclaw Bear", true);
    d.activate(wagon);
    d.pay(vec![Response::Object(bear)]);
    idle(&mut d);
    let c = d.game.chars(wagon).unwrap();
    for t in [tcg_ir::CardType::Artifact, tcg_ir::CardType::Creature, tcg_ir::CardType::Enchantment] {
        assert!(c.is(t), "{t:?}");
    }
}

/// Crew is "any number" of creatures: once the chosen ones' power is enough the player may stop
/// (Done) or tap more. Uncrewed, a Vehicle can't attack; crewed, it attacks with its abilities.
/// CR: 702.122a, 508.1a
#[test]
fn crew_any_number_and_attack() {
    let mut d = scenario(
        Spec { battlefield: vec!["Sky Skiff", "Runeclaw Bear", "Memnite"], ..Spec::default() },
        Spec::default(),
    );
    let skiff = d.find(P0, "Sky Skiff", true);
    let bear = d.find(P0, "Runeclaw Bear", true);
    let memnite = d.find(P0, "Memnite", true);
    d.activate(skiff);
    for _ in 0..5 {
        match d.pending() {
            DecisionKind::ChooseObject { .. } => break,
            _ => {
                let r = legal(&d);
                d.answer(r.iter().find(|x| matches!(x, Response::PayPart(_))).cloned().expect("the crew part"));
            }
        }
    }
    assert!(!legal(&d).contains(&Response::Object(skiff)), "a Vehicle doesn't crew itself");
    assert!(!legal(&d).contains(&Response::Done), "no power chosen yet");
    d.answer(Response::Object(bear));
    let r = legal(&d);
    assert!(
        r.contains(&Response::Done) && r.contains(&Response::Object(memnite)),
        "enough: stop, or tap more: {r:?} {:?}",
        d.pending()
    );
    d.answer(Response::Done);
    idle(&mut d);
    let tapped = |d: &Driver, o| d.game.view(Audience::Omniscient).battlefield.iter().any(|x| x.id == o && x.tapped);
    assert!(tapped(&d, bear) && !tapped(&d, memnite));
    d.pass_until(|g| matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Declare(DeclareKind::Attackers))));
    assert!(legal(&d).contains(&Response::Attack { attacker: skiff, defender: P1 }), "crewed: it can attack");
    d.answer(Response::Attack { attacker: skiff, defender: P1 });
    if legal(&d).contains(&Response::Done) {
        d.answer(Response::Done);
    }
    d.pass_until(|g| g.step() == Some(Step::EndOfCombat) || g.turn_number() == 2);
    assert_eq!(d.game.view(Audience::Omniscient).players[1].life, 18);
}

/// Morph: cast face down for {3} as a 2/2 creature with no name, text, subtypes or mana cost;
/// nothing an opponent sees (the view, the log) names the card while it's face down; its
/// controller may turn it face up any time they have priority by paying its morph cost, a
/// special action (no stack), and it is the same permanent, now with its own characteristics.
/// CR: 702.37a, 702.37c, 702.37e, 708.2a, 708.4, 708.5, 708.8, 116.2b
#[test]
fn morph() {
    let mut d = scenario(
        Spec { battlefield: vec!["Plains"; 7], hand: vec!["Exalted Angel"], ..Spec::default() },
        Spec::default(),
    );
    let held = d.find(P0, "Exalted Angel", false);
    let card = d.game.view(Audience::Omniscient).players[0].hand.iter().find(|o| o.id == held).unwrap().card.unwrap();
    d.answer(Response::Cast(held));
    // The way to cast it, before it moves: the face-down way is offered (the last one).
    let DecisionKind::ChooseNumber { reason: Reason::CastingCost, max, .. } = d.pending() else {
        panic!("the way to cast it first: {:?}", d.pending())
    };
    d.answer(Response::Number(max));
    d.pay(vec![]);
    idle(&mut d);
    let down = *d
        .game
        .battlefield()
        .iter()
        .find(|&&o| d.game.view(Audience::Player(P0)).battlefield.iter().any(|x| x.id == o && x.card == Some(card)))
        .expect("on the battlefield");
    let c = d.game.chars(down).unwrap();
    assert_eq!((c.name.as_str(), c.power, c.toughness), ("", Some(2), Some(2)), "a nameless 2/2");
    assert!(c.is(tcg_ir::CardType::Creature) && c.subtypes.is_empty() && c.mana_cost.is_none() && !c.has("flying"));
    let untapped = |d: &Driver| d.game.view(Audience::Omniscient).battlefield.iter().filter(|o| !o.tapped).count();
    assert_eq!(untapped(&d), 4 + 1, "{{3}} paid: four Plains left, and the face-down creature");
    // The invariant: P1 never sees which card it is.
    let theirs = d.game.view(Audience::Player(P1));
    let seen = theirs.battlefield.iter().find(|o| o.id == down).unwrap();
    assert_eq!(seen.card, None, "the opponent's view doesn't name it");
    assert_eq!((seen.power, seen.toughness), (Some(2), Some(2)), "its face-down characteristics are public");
    let leak = format!("{:?}", d.game.events(Audience::Player(P1)));
    assert!(!leak.contains(&format!("{card:?}")), "the opponent's log never names it");
    assert!(!format!("{:?}", d.game.events(Audience::Player(P0))).is_empty());
    // P1 can't turn it face up; P0 can, at priority, as a special action.
    let up = Response::TurnFaceUp(down);
    assert!(legal(&d).contains(&up), "its controller may turn it face up");
    d.answer(up);
    d.pay(vec![]);
    assert_eq!(d.game.stack_len(), 0, "no stack");
    let c = d.game.chars(down).expect("the same permanent (708.8)");
    assert_eq!((c.name.as_str(), c.power, c.toughness), ("Exalted Angel", Some(4), Some(5)));
    assert!(c.has("flying"));
    assert_eq!(d.game.view(Audience::Player(P1)).battlefield.iter().find(|o| o.id == down).unwrap().card, Some(card));
    assert_eq!(untapped(&d), 1, "{{2}}{{W}}{{W}} paid");
    assert!(!legal(&d).contains(&Response::TurnFaceUp(down)), "face up: nothing to turn");
}

/// A face-down permanent that leaves the battlefield is revealed to all (708.9): once the 2/2
/// dies, the opponent's view of the graveyard and their log name the card.
/// CR: 708.9
#[test]
fn face_down_revealed_when_it_leaves() {
    let mut d = scenario(
        Spec { battlefield: vec!["Plains"; 3], hand: vec!["Exalted Angel"], ..Spec::default() },
        Spec { battlefield: vec!["Mountain"], hand: vec!["Shock"], ..Spec::default() },
    );
    let held = d.find(P0, "Exalted Angel", false);
    let card = d.game.view(Audience::Omniscient).players[0].hand.iter().find(|o| o.id == held).unwrap().card.unwrap();
    // {3} only: the face-down way is the only one, chosen without a question.
    d.answer(Response::Cast(held));
    d.pay(vec![]);
    idle(&mut d);
    let down = *d.game.battlefield().iter().find(|&&o| d.game.chars(o).is_some_and(|c| c.name.is_empty())).unwrap();
    assert!(!format!("{:?}", d.game.events(Audience::Player(P1))).contains(&format!("{card:?}")));
    d.pass_until(|g| g.pending().is_some_and(|p| p.decider == P1 && matches!(p.kind, DecisionKind::Priority)));
    d.cast(P1, "Shock", &[TargetChoice::Object(down)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let theirs = d.game.view(Audience::Player(P1));
    assert!(theirs.players[0].graveyard.iter().any(|o| o.card == Some(card)), "revealed in the graveyard");
    assert!(format!("{:?}", d.game.events(Audience::Player(P1))).contains(&format!("{card:?}")), "and in the log");
}

/// Megamorph: turned face up for its megamorph cost, it gets a +1/+1 counter as it turns.
/// CR: 702.37b, 708.11
#[test]
fn megamorph() {
    let mut d = scenario(
        Spec { battlefield: [vec!["Island"; 4]].concat(), hand: vec!["Gudul Lurker"], ..Spec::default() },
        Spec::default(),
    );
    let held = d.find(P0, "Gudul Lurker", false);
    d.answer(Response::Cast(held));
    let DecisionKind::ChooseNumber { max, .. } = d.pending() else { panic!("{{U}} or face down for {{3}}") };
    d.answer(Response::Number(max));
    d.pay(vec![]);
    idle(&mut d);
    let down = *d.game.battlefield().iter().find(|&&o| d.game.chars(o).is_some_and(|c| c.name.is_empty())).unwrap();
    d.answer(Response::TurnFaceUp(down));
    d.pay(vec![]);
    let c = d.game.chars(down).unwrap();
    assert_eq!((c.name.as_str(), c.power, c.toughness), ("Gudul Lurker", Some(2), Some(2)), "1/1 and a counter");
}

fn face_down_mine(d: &Driver) -> ObjectId {
    *d.game
        .battlefield()
        .iter()
        .find(|&&o| d.game.chars(o).is_some_and(|c| c.name.is_empty()))
        .expect("a face-down permanent")
}

/// Disguise: cast face down for {3}, a 2/2 with ward {2} (an opponent's spell targeting it is
/// countered unless they pay {2}); turned face up for its disguise cost, it loses that ward.
/// CR: 702.168a, 702.168d, 708.2
#[test]
fn disguise() {
    let mut d = scenario(
        Spec { battlefield: vec!["Plains"; 8], hand: vec!["Defenestrated Phantom"], ..Spec::default() },
        Spec { battlefield: vec!["Mountain"; 3], hand: vec!["Shock"], ..Spec::default() },
    );
    let held = d.find(P0, "Defenestrated Phantom", false);
    d.answer(Response::Cast(held));
    let DecisionKind::ChooseNumber { max, .. } = d.pending() else { panic!() };
    d.answer(Response::Number(max));
    d.pay(vec![]);
    idle(&mut d);
    let down = face_down_mine(&d);
    let c = d.game.chars(down).unwrap();
    assert!(c.has("ward") && !c.has("flying") && c.power == Some(2));
    // Ward {2}: P1 declines, Shock is countered.
    d.pass_until(|g| g.pending().is_some_and(|p| p.decider == P1 && matches!(p.kind, DecisionKind::Priority)));
    d.cast(P1, "Shock", &[TargetChoice::Object(down)], vec![]);
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::YesNo { .. })));
    d.answer(Response::Bool(false));
    d.pass_until(|g| g.stack_len() == 0);
    assert!(d.game.chars(down).is_some(), "countered by ward");
    d.pass_until(|g| {
        g.turn_number() == 3 && g.pending().is_some_and(|p| p.decider == P0 && matches!(p.kind, DecisionKind::Priority))
    });
    d.answer(Response::TurnFaceUp(down));
    d.pay(vec![]);
    let c = d.game.chars(down).unwrap();
    assert_eq!((c.name.as_str(), c.power), ("Defenestrated Phantom", Some(4)));
    assert!(c.has("flying") && !c.has("ward"));
}

/// Manifest: the top card of the library onto the battlefield face down, a 2/2 the opponent
/// can't identify; a creature card may be turned face up for its mana cost, an instant can't.
/// CR: 701.40a, 701.40b, 701.40g, 708.5
#[test]
fn manifest() {
    for (top, creature) in [("Runeclaw Bear", true), ("Shock", false)] {
        let mut d = scenario(
            Spec {
                battlefield: vec!["Forest"; 6],
                hand: vec!["Formless Nurturing"],
                library: Some(vec![top; 30]),
                ..Spec::default()
            },
            Spec::default(),
        );
        d.cast(P0, "Formless Nurturing", &[], vec![]);
        idle(&mut d);
        let down = face_down_mine(&d);
        assert_eq!(pt(&d, down), (Some(3), Some(3)), "a 2/2 and the counter");
        assert_eq!(d.game.view(Audience::Player(P1)).battlefield.iter().find(|o| o.id == down).unwrap().card, None);
        let up = Response::TurnFaceUp(down);
        assert_eq!(legal(&d).contains(&up), creature, "{top}: only a creature card turns face up");
        if creature {
            d.answer(up);
            d.pay(vec![]);
            let c = d.game.chars(down).unwrap();
            assert_eq!((c.name.as_str(), c.power), ("Runeclaw Bear", Some(3)), "its own 2/2 and the counter");
        }
    }
}

/// Cloak: a face-down 2/2 with ward {2}; Cryptic Coat attaches to it.
/// CR: 701.58a, 701.58b
#[test]
fn cloak() {
    let mut d = scenario(
        Spec {
            battlefield: vec!["Island"; 5],
            hand: vec!["Cryptic Coat"],
            library: Some(vec!["Runeclaw Bear"; 30]),
            ..Spec::default()
        },
        Spec::default(),
    );
    d.cast(P0, "Cryptic Coat", &[], vec![]);
    idle(&mut d);
    let down = face_down_mine(&d);
    let c = d.game.chars(down).unwrap();
    assert!(c.has("ward"), "cloaked: ward {{2}}");
    assert_eq!(pt(&d, down), (Some(3), Some(2)), "equipped: +1/+0");
    assert!(!legal(&d).contains(&Response::TurnFaceUp(down)), "{{1}}{{G}} can't be paid with Islands");
}

/// Adventure: cast as its Adventure (a sorcery named Alter Fate, the Adventure's cost and spell);
/// as it resolves it is exiled, not put into the graveyard, and its owner may then cast the
/// creature from exile (not as an Adventure again).
/// CR: 716.3, 716.3a, 716.3b, 716.3d, 716.4
#[test]
fn adventure() {
    let mut d = scenario(
        Spec {
            battlefield: vec!["Swamp"; 4],
            hand: vec!["Order of Midnight"],
            graveyard: vec!["Runeclaw Bear"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let held = d.find(P0, "Order of Midnight", false);
    let bear = d.game.view(Audience::Omniscient).players[0].graveyard[0].id;
    d.answer(Response::Cast(held));
    let DecisionKind::ChooseNumber { reason: Reason::CastingCost, max, .. } = d.pending() else {
        panic!("normally or as an Adventure: {:?}", d.pending())
    };
    d.answer(Response::Number(max));
    for _ in 0..5 {
        if let DecisionKind::ChooseTarget { .. } = d.pending() {
            d.answer(Response::Target(TargetChoice::Object(bear)));
        } else {
            break;
        }
    }
    let spell = *d.game.view(Audience::Omniscient).stack.iter().map(|o| &o.id).next().expect("on the stack");
    let c = d.game.chars(spell).unwrap();
    assert_eq!(c.name, "Alter Fate", "716.3b: only the Adventure's characteristics");
    assert!(c.is(tcg_ir::CardType::Sorcery) && !c.is(tcg_ir::CardType::Creature));
    d.pay(vec![]);
    idle(&mut d);
    let v = d.game.view(Audience::Omniscient);
    assert!(
        v.players[0].hand.iter().any(|o| d.game.chars(o.id).is_some_and(|c| c.name == "Runeclaw Bear")),
        "returned"
    );
    assert!(v.players[0].graveyard.is_empty(), "716.3d: not into the graveyard");
    let exiled =
        v.exile.iter().find(|o| d.game.chars(o.id).is_some_and(|c| c.name == "Order of Midnight")).expect("exiled").id;
    assert!(legal(&d).contains(&Response::Cast(exiled)), "it may be cast from exile");
    d.answer(Response::Cast(exiled));
    assert!(
        !matches!(d.pending(), DecisionKind::ChooseNumber { reason: Reason::CastingCost, .. }),
        "not as an Adventure"
    );
    d.pay(vec![]);
    idle(&mut d);
    let order = d.find(P0, "Order of Midnight", true);
    assert!(d.game.chars(order).unwrap().has("flying"));
}

/// Modal double-faced cards: a land back face is played back face up (enters tapped here); a
/// Pathway may be played as either face; a back face that's a spell is cast for its own cost and
/// stays back face up onto the battlefield; elsewhere the card is front face up.
/// CR: 712.3, 712.8b, 712.8c, 712.11, 305.1
#[test]
fn modal_double_faced() {
    let name = |d: &Driver, o| d.game.chars(o).unwrap().name.clone();
    // Akoum Warrior // Akoum Teeth: only the back face is a land.
    let mut d = scenario(Spec { hand: vec!["Akoum Warrior"], ..Spec::default() }, Spec::default());
    let card = d.find(P0, "Akoum Warrior", false);
    assert!(!legal(&d).contains(&Response::PlayLand(card)), "the front isn't a land");
    d.answer(Response::PlayLandBack(card));
    let teeth = *d.game.battlefield().iter().find(|&&o| name(&d, o) == "Akoum Teeth").expect("back face up");
    assert!(d.game.view(Audience::Omniscient).battlefield.iter().any(|o| o.id == teeth && o.tapped), "enters tapped");
    // A Pathway: either face.
    for (back, face) in [(false, "Barkchannel Pathway"), (true, "Tidechannel Pathway")] {
        let mut d = scenario(Spec { hand: vec!["Barkchannel Pathway"], ..Spec::default() }, Spec::default());
        let card = d.find(P0, "Barkchannel Pathway", false);
        d.answer(if back { Response::PlayLandBack(card) } else { Response::PlayLand(card) });
        assert!(d.game.battlefield().iter().any(|&o| name(&d, o) == face), "{face}");
    }
    // A creature back face, cast for its own cost.
    let prelude = tcg_lang::load_prelude(&std::fs::read_to_string("../../cards/prelude.card").unwrap()).unwrap();
    let src = r#"(card "Front Sprout" (layout modal-dfc) (cost {G}) (types creature) (pt 1 1)
  (back-face "Back Tree" (cost {2}{G}) (types creature) (pt 3 2)))"#;
    let cards = tcg_lang::compile_source(src, &prelude).unwrap();
    let mut d = tcg_harness::scenario_with(
        cards,
        Spec { battlefield: vec!["Forest"; 3], hand: vec!["Front Sprout"], ..Spec::default() },
        Spec { battlefield: vec!["Mountain"], hand: vec!["Shock"], ..Spec::default() },
    );
    let card = d.find(P0, "Front Sprout", false);
    d.answer(Response::Cast(card));
    let DecisionKind::ChooseNumber { reason: Reason::CastingCost, max, .. } = d.pending() else {
        panic!("which face: {:?}", d.pending())
    };
    d.answer(Response::Number(max));
    let spell = d.game.view(Audience::Omniscient).stack[0].id;
    assert_eq!(name(&d, spell), "Back Tree", "712.8c: only the back face is on the stack");
    d.pay(vec![]);
    idle(&mut d);
    let tree = *d.game.battlefield().iter().find(|&&o| name(&d, o) == "Back Tree").expect("back face up");
    assert_eq!(pt(&d, tree), (Some(3), Some(2)));
    let untapped =
        d.game.view(Audience::Omniscient).battlefield.iter().filter(|o| !o.tapped && o.controller == P0).count();
    assert_eq!(untapped, 1, "{{2}}{{G}} paid: only the Tree is untapped");
    // In the graveyard it is front face up.
    d.pass_until(|g| g.pending().is_some_and(|p| p.decider == P1 && matches!(p.kind, DecisionKind::Priority)));
    d.cast(P1, "Shock", &[TargetChoice::Object(tree)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let gy = d.game.view(Audience::Omniscient).players[0].graveyard.clone();
    assert!(gy.iter().any(|o| name(&d, o.id) == "Front Sprout"), "front face up elsewhere");
}

/// Split cards: in the hand and graveyard, the halves' combined characteristics (both names, the
/// combined mana cost and its mana value, both colors); cast as one half only, chosen before it
/// moves, and on the stack only that half exists; a half that can't be cast isn't offered.
/// CR: 709.2, 709.3, 709.3a, 709.3b, 709.4, 709.4b
#[test]
fn split_card() {
    let mut d = scenario(
        Spec {
            battlefield: vec!["Mountain", "Forest", "Forest", "Forest"],
            hand: vec!["Assault // Battery"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let card = d.find(P0, "Assault // Battery", false);
    let c = d.game.chars(card).unwrap();
    assert_eq!((c.name.as_str(), c.mana_value), ("Assault // Battery", 5), "709.4: combined in the hand");
    assert_eq!(c.colors.count_ones(), 2, "red and green");
    d.answer(Response::Cast(card));
    let DecisionKind::ChooseNumber { reason: Reason::CastingCost, max: 1, .. } = d.pending() else {
        panic!("which half: {:?}", d.pending())
    };
    d.answer(Response::Number(0));
    if let DecisionKind::ChooseTarget { .. } = d.pending() {
        d.answer(Response::Target(TargetChoice::Player(P1)));
    }
    let spell = d.game.view(Audience::Omniscient).stack[0].id;
    let c = d.game.chars(spell).unwrap();
    assert_eq!((c.name.as_str(), c.mana_value), ("Assault", 1), "709.3b: only the half being cast");
    assert_eq!(c.colors.count_ones(), 1);
    d.pay(vec![]);
    idle(&mut d);
    assert_eq!(d.game.view(Audience::Omniscient).players[1].life, 18);
    let gy = d.game.view(Audience::Omniscient).players[0].graveyard[0].id;
    assert_eq!(d.game.chars(gy).unwrap().name, "Assault // Battery", "combined again in the graveyard");
    // Only Forests: Battery is the one way, chosen without a question.
    let mut d = scenario(
        Spec { battlefield: vec!["Forest"; 4], hand: vec!["Assault // Battery"], ..Spec::default() },
        Spec::default(),
    );
    let card = d.find(P0, "Assault // Battery", false);
    d.answer(Response::Cast(card));
    assert!(!matches!(d.pending(), DecisionKind::ChooseNumber { reason: Reason::CastingCost, .. }));
    d.pay(vec![]);
    idle(&mut d);
    assert!(d.game.battlefield().iter().any(|&o| d.game.chars(o).is_some_and(|c| c.name == "Elephant")));
}

/// Kicker {X}: kicked, X is announced (601.2b) and paid with the kicker; the permanent's
/// enters trigger reads the X of the spell it was (107.3m): Verdeloth kicked with X=2 makes two
/// Saprolings and costs {6}{G}{G}.
/// CR: 702.33a, 601.2b, 107.3m
#[test]
fn kicker_with_x() {
    let mut d = scenario(
        Spec { battlefield: vec!["Forest"; 8], hand: vec!["Verdeloth the Ancient"], ..Spec::default() },
        Spec::default(),
    );
    let card = d.find(P0, "Verdeloth the Ancient", false);
    d.answer(Response::Cast(card));
    kick(&mut d, true);
    assert!(
        matches!(d.game.pending().map(|p| &p.kind), Some(DecisionKind::ChooseNumber { reason: Reason::ChooseX, .. })),
        "X is announced with the kicker: {:?}",
        d.game.pending()
    );
    d.answer(Response::Number(2));
    d.pay(vec![]);
    idle(&mut d);
    let v = d.game.view(Audience::Omniscient);
    let saprolings = v
        .battlefield
        .iter()
        .filter(|o| d.game.chars(o.id).is_some_and(|c| c.subtypes.iter().any(|s| s == "saproling")))
        .count();
    assert_eq!(saprolings, 2);
    assert!(v.battlefield.iter().filter(|o| o.tapped).count() == 8, "{{4}}{{G}}{{G}} plus {{X}}=2");
}
