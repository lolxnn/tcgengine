//! Mirrodin Besieged: battle cry, tokens sized by their effect, the Zeniths, damage to a player
//! or planeswalker.

use tcg_harness::{P0, P1, Spec, scenario};
use tcg_ir::CardType;
use tcg_kernel::*;

fn attackers(d: &mut tcg_harness::Driver) {
    d.pass_until(|g| matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Declare(DeclareKind::Attackers))));
}

/// Battle cry pumps each other attacking creature, not itself, until end of turn.
/// CR: 702.91a, 611.2c
#[test]
fn battle_cry_pumps_the_other_attackers() {
    let mut d =
        scenario(Spec { battlefield: vec!["Accorder Paladin", "Runeclaw Bear"], ..Spec::default() }, Spec::default());
    attackers(&mut d);
    let paladin = d.find(P0, "Accorder Paladin", true);
    let bear = d.find(P0, "Runeclaw Bear", true);
    d.answer(Response::Attack { attacker: paladin, defender: P1 });
    d.answer(Response::Attack { attacker: bear, defender: P1 });
    d.pass_until(|g| g.step() == Some(Step::DeclareBlockers));
    let power = |d: &tcg_harness::Driver, o| d.game.chars(o).and_then(|c| c.power);
    assert_eq!(power(&d, bear), Some(3), "2 + 1 from battle cry");
    assert_eq!(power(&d, paladin), Some(3), "its own battle cry doesn't count it");
    d.pass_until(|g| g.step() == Some(Step::EndOfCombat));
    assert_eq!(d.game.life(P1), 14, "3 + 3 unblocked");
}

/// "Create an X/X token, where X is the number of creatures destroyed this way": the token's
/// power and toughness are set by the effect, as part of its copiable values.
/// CR: 111.3, 707.2
#[test]
fn a_token_sized_by_its_effect() {
    let mut d = scenario(
        Spec {
            battlefield: [vec!["Plains"; 6], vec!["Runeclaw Bear", "Memnite"]].concat(),
            hand: vec!["Phyrexian Rebirth"],
            ..Spec::default()
        },
        Spec { battlefield: vec!["Runeclaw Bear"], ..Spec::default() },
    );
    d.cast(P0, "Phyrexian Rebirth", &[], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let horror = d.find(P0, "Phyrexian Horror", true);
    let c = d.game.chars(horror).expect("the token");
    assert_eq!((c.power, c.toughness), (Some(3), Some(3)), "three creatures destroyed");
    assert!(c.is(CardType::Artifact) && c.is(CardType::Creature));
}

/// White Sun's Zenith creates X tokens, then its owner shuffles it into their library instead of
/// it going to the graveyard.
/// CR: 107.3, 608.2n, 701.24
#[test]
fn a_zenith_shuffles_itself_into_the_library() {
    let mut d = scenario(
        Spec { battlefield: vec!["Plains"; 5], hand: vec!["White Sun's Zenith"], ..Spec::default() },
        Spec::default(),
    );
    let library = d.game.view(Audience::Omniscient).players[0].library;
    let zenith = d.find(P0, "White Sun's Zenith", false);
    d.answer(Response::Cast(zenith));
    d.answer(Response::Number(2));
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let v = d.game.view(Audience::Omniscient);
    let cats = v
        .battlefield
        .iter()
        .filter(|o| o.card.and_then(|c| d.game.db().get(c)).is_some_and(|c| c.name == "Cat"))
        .count();
    assert_eq!(cats, 2, "X = 2");
    assert_eq!(v.players[0].library, library + 1, "in the library");
    assert!(v.players[0].graveyard.is_empty(), "not in the graveyard");
}

/// Concussive Bolt at a player: with metalcraft, that player's creatures can't block this turn
/// ("controlled by that player or by that planeswalker's controller").
/// CR: 115.4, 207.2c, 509.1a
#[test]
fn damage_to_a_player_with_metalcraft_stops_their_blockers() {
    let mut d = scenario(
        Spec {
            battlefield: [vec!["Mountain"; 5], vec!["Memnite", "Memnite", "Memnite", "Runeclaw Bear"]].concat(),
            hand: vec!["Concussive Bolt"],
            ..Spec::default()
        },
        Spec { battlefield: vec!["Runeclaw Bear"], ..Spec::default() },
    );
    d.cast(P0, "Concussive Bolt", &[TargetChoice::Player(P1)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(d.game.life(P1), 16);
    attackers(&mut d);
    let bear = d.find(P0, "Runeclaw Bear", true);
    d.answer(Response::Attack { attacker: bear, defender: P1 });
    d.pass_until(|g| {
        g.step() == Some(Step::EndOfCombat)
            || matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Declare(DeclareKind::Blockers)))
    });
    if matches!(d.game.pending().map(|p| &p.kind), Some(DecisionKind::Declare(DeclareKind::Blockers))) {
        let mut legal = Vec::new();
        d.game.legal(&mut legal);
        assert!(!legal.iter().any(|r| matches!(r, Response::Block { .. })), "no creature of P1 may block: {legal:?}");
    }
    d.pass_until(|g| g.step() == Some(Step::EndOfCombat));
    assert_eq!(d.game.life(P1), 14, "the Bear got through");
}
