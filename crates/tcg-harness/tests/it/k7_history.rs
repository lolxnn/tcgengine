//! Turn history, X in activation costs, sacrifice and unattach patterns (Scars of Mirrodin).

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

fn on_battlefield(d: &Driver, id: ObjectId) -> bool {
    d.game.view(Audience::Omniscient).battlefield.iter().any(|o| o.id == id)
}

/// "The number of creatures that died this turn" counts the sacrificed one and the target.
/// CR: 700.4
#[test]
fn creatures_that_died_this_turn() {
    let mut d = scenario(
        Spec {
            battlefield: [vec!["Runeclaw Bear"], vec!["Swamp"; 4]].concat(),
            hand: vec!["Flesh Allergy"],
            ..Spec::default()
        },
        Spec { battlefield: vec!["Elite Vanguard"], ..Spec::default() },
    );
    let bear = d.find(P0, "Runeclaw Bear", true);
    let vanguard = d.find(P1, "Elite Vanguard", true);
    d.cast(P0, "Flesh Allergy", &[TargetChoice::Object(vanguard)], vec![Response::Object(bear)]);
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(d.game.view(Audience::Omniscient).players[1].life, 18, "two creatures died this turn");
}

/// "If that player had another land enter the battlefield under their control this turn."
/// CR: 603.4
#[test]
fn another_land_this_turn() {
    let mut d = scenario(
        Spec { battlefield: vec!["Tunnel Ignus"], ..Spec::default() },
        Spec { battlefield: vec!["Forest", "Forest"], hand: vec!["Forest", "Rampant Growth"], ..Spec::default() },
    );
    d.pass_until(|g| {
        g.active_player() == P1
            && g.step() == Some(Step::PrecombatMain)
            && g.pending().is_some_and(|p| p.decider == P1 && matches!(p.kind, DecisionKind::Priority))
    });
    let play = legal(&d).into_iter().find(|r| matches!(r, Response::PlayLand(_))).expect("a land to play");
    d.answer(play);
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(d.game.view(Audience::Omniscient).players[1].life, 20, "the first land: no other land yet");
    d.cast(P1, "Rampant Growth", &[], vec![]);
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::ChooseObject { .. })));
    let DecisionKind::ChooseObject { from, .. } = d.pending() else { unreachable!() };
    d.answer(Response::Object(from[0]));
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(d.game.view(Audience::Omniscient).players[1].life, 17, "the second land: 3 damage");
}

/// X in an activation cost is announced; the targets may depend on it.
/// CR: 602.2b, 107.3
#[test]
fn x_in_an_activation_cost() {
    let mut d = scenario(
        Spec { battlefield: [vec!["Geth, Lord of the Vault"], vec!["Swamp"; 3]].concat(), ..Spec::default() },
        Spec { graveyard: vec!["Runeclaw Bear", "Siege Mastodon"], ..Spec::default() },
    );
    let geth = d.find(P0, "Geth, Lord of the Vault", true);
    let library = d.game.view(Audience::Omniscient).players[1].library;
    d.activate(geth);
    assert!(pending(&d.game, |k| matches!(k, DecisionKind::ChooseNumber { reason: Reason::ChooseX, .. })));
    d.answer(Response::Number(2));
    let DecisionKind::ChooseTarget { among, .. } = d.pending() else { panic!("{:?}", d.pending()) };
    assert_eq!(among.len(), 1, "only the mana value 2 card: {among:?}");
    d.answer(Response::Target(among[0]));
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let v = d.game.view(Audience::Omniscient);
    let bear = v.battlefield.iter().find(|o| d.game.chars(o.id).is_some_and(|c| c.name == "Runeclaw Bear"));
    assert!(bear.is_some_and(|b| b.controller == P0 && b.tapped), "returned tapped under Geth's controller");
    assert_eq!(v.players[1].library, library - 2, "that player mills X = 2");
}

/// Steel Hellkite: X destroys the nonland permanents with mana value X of the players it dealt
/// combat damage to this turn.
/// CR: 602.2b, 120
#[test]
fn steel_hellkite_after_combat_damage() {
    let mut d = scenario(
        Spec { battlefield: [vec!["Steel Hellkite"], vec!["Plains"; 2]].concat(), ..Spec::default() },
        Spec { battlefield: vec!["Runeclaw Bear", "Siege Mastodon"], ..Spec::default() },
    );
    let kite = d.find(P0, "Steel Hellkite", true);
    let bear = d.find(P1, "Runeclaw Bear", true);
    let mastodon = d.find(P1, "Siege Mastodon", true);
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::Declare(DeclareKind::Attackers))));
    d.answer(Response::Attack { attacker: kite, defender: P1 });
    if legal(&d).contains(&Response::Done) {
        d.answer(Response::Done);
    }
    d.pass_until(|g| g.step() == Some(Step::PostcombatMain));
    let x_ability = legal(&d)
        .into_iter()
        .find(|r| matches!(r, Response::Activate { source, ability: 2, .. } if *source == kite))
        .expect("the {X} ability");
    d.answer(x_ability);
    d.answer(Response::Number(2));
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert!(!on_battlefield(&d, bear), "mana value 2: destroyed");
    assert!(on_battlefield(&d, mastodon), "mana value 5: kept");
}

/// "Whenever you sacrifice another permanent" sees a sacrifice made as a cost.
/// CR: 701.21a
#[test]
fn sacrifice_trigger() {
    let mut d = scenario(
        Spec {
            battlefield: [vec!["Furnace Celebration", "Runeclaw Bear"], vec!["Swamp"; 4], vec!["Mountain"; 2]].concat(),
            hand: vec!["Flesh Allergy"],
            ..Spec::default()
        },
        Spec { battlefield: vec!["Elite Vanguard"], ..Spec::default() },
    );
    let bear = d.find(P0, "Runeclaw Bear", true);
    let vanguard = d.find(P1, "Elite Vanguard", true);
    d.cast(P0, "Flesh Allergy", &[TargetChoice::Object(vanguard)], vec![Response::Object(bear)]);
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::ChooseTarget { .. })));
    d.answer(Response::Target(TargetChoice::Player(P1)));
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::YesNo { .. })));
    d.answer(Response::Bool(true));
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    // 2 from Furnace Celebration, then 2 from Flesh Allergy (two creatures died).
    assert_eq!(d.game.view(Audience::Omniscient).players[1].life, 16);
}

/// Moving an Equipment to another creature unattaches it from the first.
/// CR: 701.3
#[test]
fn unattached_from_a_permanent() {
    let mut d = scenario(
        Spec {
            battlefield: [vec!["Grafted Exoskeleton", "Runeclaw Bear", "Siege Mastodon"], vec!["Plains"; 4]].concat(),
            ..Spec::default()
        },
        Spec::default(),
    );
    let exo = d.find(P0, "Grafted Exoskeleton", true);
    let bear = d.find(P0, "Runeclaw Bear", true);
    let mastodon = d.find(P0, "Siege Mastodon", true);
    for target in [bear, mastodon] {
        d.activate(exo);
        d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::ChooseTarget { .. })));
        d.answer(Response::Target(TargetChoice::Object(target)));
        d.pay(vec![]);
        d.pass_until(|g| g.stack_len() == 0);
    }
    assert!(!on_battlefield(&d, bear), "unattached from the Bear: it's sacrificed");
    assert!(on_battlefield(&d, mastodon));
}
