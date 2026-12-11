//! Scars of Mirrodin, third batch: spells that target, copy exceptions, reveal until, abilities
//! of other objects, restricted card names, losing control.

use tcg_harness::{Driver, P0, P1, Spec, scenario};
use tcg_kernel::*;

fn pending(g: &Game, f: impl Fn(&DecisionKind) -> bool) -> bool {
    g.pending().is_some_and(|p| f(&p.kind))
}

fn legal(d: &Driver) -> Vec<Response> {
    let mut out = Vec::new();
    d.game.legal(&mut out);
    out
}

fn named(d: &Driver, name: &str) -> Vec<ObjectId> {
    let v = d.game.view(Audience::Omniscient);
    v.battlefield.iter().filter(|o| d.game.chars(o.id).is_some_and(|c| c.name == name)).map(|o| o.id).collect()
}

/// "Counter target spell that targets a permanent you control."
/// CR: 115.9b
#[test]
fn spell_that_targets_your_permanent() {
    let mut d = scenario(
        Spec { battlefield: vec!["Runeclaw Bear", "Island"], hand: vec!["Turn Aside"], ..Spec::default() },
        Spec { battlefield: vec!["Mountain", "Mountain"], hand: vec!["Shock", "Shock"], ..Spec::default() },
    );
    let bear = d.find(P0, "Runeclaw Bear", true);
    d.answer(Response::Pass);
    d.cast(P1, "Shock", &[TargetChoice::Object(bear)], vec![]);
    d.cast(P1, "Shock", &[TargetChoice::Player(P0)], vec![]);
    while d.decider() != P0 {
        d.answer(Response::Pass);
    }
    let stack = d.game.view(Audience::Omniscient).stack;
    let (at_bear, at_player) = (stack[0].id, stack[1].id);
    let card = d.find(P0, "Turn Aside", false);
    d.answer(Response::Cast(card));
    let DecisionKind::ChooseTarget { among, .. } = d.pending() else { panic!("{:?}", d.pending()) };
    assert!(among.contains(&TargetChoice::Object(at_bear)));
    assert!(!among.contains(&TargetChoice::Object(at_player)), "the Shock at a player isn't a legal target");
}

/// "Except it's 7/7": the copy's power and toughness; a copied */* ability isn't copied.
/// CR: 707.9b, 707.9d
#[test]
fn copy_exception_sets_power_and_toughness() {
    let mut d = scenario(
        Spec {
            battlefield: [vec!["Dungrove Elder"], vec!["Island"; 7], vec!["Forest"]].concat(),
            hand: vec!["Quicksilver Gargantuan"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let jug = d.find(P0, "Dungrove Elder", true);
    d.cast(P0, "Quicksilver Gargantuan", &[], vec![]);
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::YesNo { .. })));
    d.answer(Response::Bool(true));
    // The only creature is chosen without asking (609.3).
    d.pass_until(|g| g.stack_len() == 0);
    let copies = named(&d, "Dungrove Elder");
    assert_eq!(copies.len(), 2);
    let copy = copies.into_iter().find(|&o| o != jug).expect("the copy");
    let c = d.game.chars(copy).expect("chars");
    assert_eq!((c.power, c.toughness), (Some(7), Some(7)), "not the copied CDA (one Forest)");
    assert!(c.has("hexproof"), "the rest is copied");
}

/// "Reveals cards from the top of their library until they reveal an artifact card."
/// CR: 701.20
#[test]
fn reveal_until_an_artifact() {
    let mut d = scenario(
        Spec { battlefield: vec!["Island"; 4], hand: vec!["Shape Anew"], ..Spec::default() },
        Spec {
            battlefield: vec!["Memnite"],
            // Enough Myr that some stay in the library after the opening hand is drawn.
            library: Some([vec!["Iron Myr"; 10], vec!["Plains"; 20]].concat()),
            ..Spec::default()
        },
    );
    let memnite = d.find(P1, "Memnite", true);
    let library = d.game.view(Audience::Omniscient).players[1].library;
    d.cast(P0, "Shape Anew", &[TargetChoice::Object(memnite)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert!(named(&d, "Memnite").is_empty(), "sacrificed");
    let myr = named(&d, "Iron Myr");
    assert_eq!(myr.len(), 1, "the revealed artifact is put onto the battlefield");
    assert_eq!(d.game.chars(myr[0]).map(|c| c.controller), Some(P1));
    assert_eq!(d.game.view(Audience::Omniscient).players[1].library, library - 1, "the others are shuffled back");
}

/// "It has all activated abilities of all creature cards in all graveyards."
/// CR: 613.1f
#[test]
fn activated_abilities_of_graveyard_creatures() {
    let d = scenario(
        Spec { battlefield: vec!["Necrotic Ooze", "Forest", "Forest"], ..Spec::default() },
        Spec { graveyard: vec!["Blight Mamba"], ..Spec::default() },
    );
    let ooze = d.find(P0, "Necrotic Ooze", true);
    assert!(
        legal(&d).iter().any(|r| matches!(r, Response::Activate { source, .. } if *source == ooze)),
        "the Mamba's regenerate ability, on the Ooze"
    );
}

/// "Choose a nonland card name."
/// CR: 201.4a
#[test]
fn nonland_card_name() {
    let mut d = scenario(
        Spec { battlefield: vec!["Swamp"; 4], hand: vec!["Memoricide"], ..Spec::default() },
        Spec { hand: vec!["Shock"], ..Spec::default() },
    );
    d.cast(P0, "Memoricide", &[TargetChoice::Player(P1)], vec![]);
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::ChooseNumber { reason: Reason::CardName { .. }, .. })));
    let DecisionKind::ChooseNumber { reason: Reason::CardName { cards }, .. } = d.pending() else { unreachable!() };
    assert!(
        cards.iter().all(|&c| !d.game.db().get(c).expect("card").has_type(tcg_ir::CardType::Land)),
        "no land names"
    );
    let name = |c| d.game.db().get(c).expect("card").name.clone();
    assert!(cards.iter().all(|&c| name(c) != "Treasure"), "no token names");
    let shock = cards.iter().position(|&c| d.game.db().get(c).expect("card").name == "Shock").expect("Shock");
    d.answer(Response::Number(shock as u32));
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::ChooseObject { .. })));
    let DecisionKind::ChooseObject { from, .. } = d.pending() else { unreachable!() };
    for o in from {
        d.answer(Response::Object(o));
    }
    if legal(&d).contains(&Response::Done) {
        d.answer(Response::Done);
    }
    d.pass_until(|g| g.stack_len() == 0);
    let v = d.game.view(Audience::Omniscient);
    assert!(
        v.players[1].hand.iter().all(|o| d.game.chars(o.id).is_none_or(|c| c.name != "Shock")),
        "the Shock was exiled from the hand"
    );
}

/// "When you lose control of that Equipment, unattach it."
/// CR: 603.7, 701.3d
#[test]
fn losing_control_unattaches() {
    let mut d = scenario(
        Spec { battlefield: vec!["Ogre Geargrabber"], ..Spec::default() },
        Spec { battlefield: vec!["Darksteel Axe"], ..Spec::default() },
    );
    let ogre = d.find(P0, "Ogre Geargrabber", true);
    let axe = d.find(P1, "Darksteel Axe", true);
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::Declare(DeclareKind::Attackers))));
    d.answer(Response::Attack { attacker: ogre, defender: P1 });
    if legal(&d).contains(&Response::Done) {
        d.answer(Response::Done);
    }
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::ChooseTarget { .. })));
    d.answer(Response::Target(TargetChoice::Object(axe)));
    d.pass_until(|g| g.stack_len() == 0);
    let attached = |d: &Driver| {
        d.game.view(Audience::Omniscient).battlefield.iter().find(|o| o.id == axe).and_then(|o| o.attached)
    };
    assert_eq!(attached(&d), Some(ogre));
    assert_eq!(d.game.chars(axe).map(|c| c.controller), Some(P0));
    // The delayed trigger resolves early next turn (it triggers in the cleanup step, 514.3a).
    d.pass_until(|g| g.turn_number() > 1 && g.step() == Some(Step::PrecombatMain) && g.stack_len() == 0);
    assert_eq!(d.game.chars(axe).map(|c| c.controller), Some(P1), "control returns at end of turn");
    assert_eq!(attached(&d), None, "and the Axe is unattached");
}
