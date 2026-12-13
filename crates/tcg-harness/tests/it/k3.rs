//! K3 exit scenarios (v0.5 §9.5, Q20): the projection, legality, costs, `Forbid`, first strike.
//! Expected results are the stress catalog's traces, confirmed by rulings.

use tcg_harness::{Driver, P0, P1, P2, Spec, scenario, scenario_n, scenario_start_n};
use tcg_ir::CardType;
use tcg_kernel::*;

fn named(d: &Driver, p: PlayerId, name: &str) -> std::sync::Arc<Chars> {
    d.game.chars(d.find(p, name, true)).unwrap()
}

/// Humility rulings 2006-02-01, 2009-10-01.
/// CR: 613.6, 613.7, 613.1d, 613.1f, 613.4b
#[test]
fn humility_and_opalescence_in_both_timestamp_orders() {
    // Opalescence older: Humility ends 1/1 with no abilities.
    let d = scenario(
        Spec { battlefield: vec!["Opalescence", "Humility", "Runeclaw Bear"], ..Spec::default() },
        Spec::default(),
    );
    let h = named(&d, P0, "Humility");
    assert!(h.is(CardType::Creature) && h.is(CardType::Enchantment));
    assert_eq!((h.power, h.toughness), (Some(1), Some(1)));
    assert!(h.abilities.is_empty(), "Humility lost its own ability (613.6 keeps its effect going)");
    assert_eq!(named(&d, P0, "Runeclaw Bear").power, Some(1));
    assert!(!named(&d, P0, "Opalescence").is(CardType::Creature), "doesn't animate itself");
    // Humility older: Humility ends 4/4.
    let d = scenario(Spec { battlefield: vec!["Humility", "Opalescence"], ..Spec::default() }, Spec::default());
    let h = named(&d, P0, "Humility");
    assert_eq!((h.power, h.toughness), (Some(4), Some(4)));
}

/// Urborg ruling 2021-03-19.
/// CR: 305.7, 613.8a
#[test]
fn blood_moon_turns_off_urborg_in_either_order() {
    for order in [
        vec!["Blood Moon", "Urborg, Tomb of Yawgmoth", "Forest"],
        vec!["Urborg, Tomb of Yawgmoth", "Blood Moon", "Forest"],
    ] {
        let d = scenario(Spec { battlefield: order, ..Spec::default() }, Spec::default());
        let urborg = named(&d, P0, "Urborg, Tomb of Yawgmoth");
        assert_eq!(urborg.subtypes, vec!["mountain"]);
        assert!(urborg.abilities.is_empty(), "305.7: its rules-text ability is gone");
        assert!(!named(&d, P0, "Forest").subtypes.contains(&"swamp".to_string()), "no land is a Swamp");
        // Urborg taps for {R} (305.6 from its new subtype).
        let mut legal = Vec::new();
        d.game.legal(&mut legal);
        let urborg_id = d.find(P0, "Urborg, Tomb of Yawgmoth", true);
        assert!(legal.contains(&Response::ActivateMana { source: urborg_id, ability: ManaAbility::Intrinsic(3) }));
    }
}

/// Yixlid Jailer ruling 2021-03-19.
/// CR: 113.6, 613.1f
#[test]
fn yixlid_jailer_stops_abilities_in_graveyards() {
    let skeleton_activation = |g: &Game| {
        let mut legal = Vec::new();
        g.legal(&mut legal);
        legal.iter().any(|r| matches!(r, Response::Activate { .. }))
    };
    let mut d = scenario(
        Spec { battlefield: vec!["Swamp", "Swamp"], graveyard: vec!["Reassembling Skeleton"], ..Spec::default() },
        Spec::default(),
    );
    assert!(skeleton_activation(&d.game), "it functions from the graveyard");
    let mut legal = Vec::new();
    d.game.legal(&mut legal);
    let act = legal.into_iter().find(|r| matches!(r, Response::Activate { .. })).unwrap();
    d.answer(act);
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let skeleton = d.find(P0, "Reassembling Skeleton", true);
    assert!(
        d.game.view(Audience::Omniscient).battlefield.iter().any(|o| o.id == skeleton && o.tapped),
        "returned tapped"
    );
    let d = scenario(
        Spec { battlefield: vec!["Swamp", "Swamp"], graveyard: vec!["Reassembling Skeleton"], ..Spec::default() },
        Spec { battlefield: vec!["Yixlid Jailer"], ..Spec::default() },
    );
    assert!(!skeleton_activation(&d.game), "cards in graveyards lose all abilities");
}

/// Cytoshape rulings 2006-05-01.
/// CR: 707.2, 611.2c, 514.2
#[test]
fn cytoshape_copies_until_end_of_turn() {
    let mut d = scenario(
        Spec {
            battlefield: vec!["Island", "Forest", "Forest", "Runeclaw Bear"],
            hand: vec!["Cytoshape"],
            ..Spec::default()
        },
        Spec { battlefield: vec!["Bonebreaker Giant"], ..Spec::default() },
    );
    let bear = d.find(P0, "Runeclaw Bear", true);
    d.cast(P0, "Cytoshape", &[TargetChoice::Object(bear)], vec![]);
    d.pass_until(|g| matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::ChooseObject { .. })));
    let giant = d.find(P1, "Bonebreaker Giant", true);
    d.answer(Response::Object(giant));
    d.pass_until(|g| g.stack_len() == 0);
    let c = d.game.chars(bear).unwrap();
    assert_eq!((c.name.as_str(), c.power, c.controller), ("Bonebreaker Giant", Some(4), P0));
    d.pass_until(|g| g.turn_number() == 2);
    assert_eq!(d.game.chars(bear).unwrap().name, "Runeclaw Bear", "the copy effect ended in cleanup");
}

/// Thalia rulings 2021-11-19.
/// CR: 601.2f
#[test]
fn thalia_makes_noncreature_spells_cost_more() {
    let castable = |d: &Driver| {
        let mut legal = Vec::new();
        d.game.legal(&mut legal);
        legal.iter().any(|r| matches!(r, Response::Cast(_)))
    };
    let d = scenario(
        Spec { battlefield: vec!["Mountain"], hand: vec!["Shock"], ..Spec::default() },
        Spec { battlefield: vec!["Thalia, Guardian of Thraben"], ..Spec::default() },
    );
    assert!(!castable(&d), "{{R}} + {{1}} with one land");
    let mut d = scenario(
        Spec { battlefield: vec!["Mountain", "Mountain"], hand: vec!["Shock"], ..Spec::default() },
        Spec { battlefield: vec!["Thalia, Guardian of Thraben"], ..Spec::default() },
    );
    d.cast(P0, "Shock", &[TargetChoice::Player(P1)], vec![]);
    assert!(
        d.game.view(Audience::Omniscient).battlefield.iter().filter(|o| o.controller == P0).all(|o| o.tapped),
        "both lands paid"
    );
}

/// Sudden Shock rulings 2021-03-19.
/// CR: 702.61a
#[test]
fn split_second_stops_spells_but_not_mana_abilities() {
    let mut d = scenario(
        Spec { battlefield: vec!["Mountain", "Mountain"], hand: vec!["Sudden Shock"], ..Spec::default() },
        Spec { battlefield: vec!["Island", "Island", "Island"], hand: vec!["Cancel"], ..Spec::default() },
    );
    d.cast(P0, "Sudden Shock", &[TargetChoice::Player(P1)], vec![]);
    d.answer(Response::Pass);
    assert_eq!(d.decider(), P1);
    let mut legal = Vec::new();
    d.game.legal(&mut legal);
    assert!(!legal.iter().any(|r| matches!(r, Response::Cast(_))), "Cancel can't be cast");
    assert!(legal.iter().any(|r| matches!(r, Response::ActivateMana { .. })), "mana abilities still can be activated");
    d.answer(Response::Pass);
    assert_eq!(d.game.life(P1), 18);
}

/// Platinum Angel rulings 2009-10-01.
/// CR: 101.2, 704.5b, 702.9b
#[test]
fn platinum_angel_prevents_losing_and_flies() {
    let mut d = scenario(
        Spec { battlefield: vec!["Platinum Angel"], library: Some(vec![]), ..Spec::default() },
        Spec { battlefield: vec!["Runeclaw Bear"], ..Spec::default() },
    );
    // Turn 3: P0 draws from an empty library and doesn't lose.
    d.pass_until(|g| g.turn_number() == 3 && g.step() == Some(Step::PrecombatMain));
    assert_eq!(d.game.outcome(), None);
    assert!(!d.game.view(Audience::Omniscient).players[0].lost);
    // Flying: the Bear can't block the Angel.
    d.pass_until(|g| matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Declare(DeclareKind::Attackers))));
    let angel = d.find(P0, "Platinum Angel", true);
    d.answer(Response::Attack { attacker: angel, defender: P1 });
    d.pass_until(|g| g.step() == Some(Step::EndOfCombat));
    assert_eq!(d.game.life(P1), 16, "unblocked: the Bear had no legal block");
}

/// 704.5b counts the draws from an empty library since the last check only: one made while the
/// player couldn't lose isn't found again by a later check (three players, so the game goes on).
/// CR: 704.5b, 704.3, 104.3c, 103.8c
#[test]
fn an_empty_library_draw_under_platinum_angel_isnt_found_again_later() {
    let lost = |d: &Driver, p: PlayerId| d.game.view(Audience::Omniscient).players[p.0 as usize].lost;
    // 103.8c: no one skips their first draw; P0 draws from an empty library under the Angel.
    let mut d = scenario_n(
        vec![
            Spec {
                battlefield: vec!["Platinum Angel", "Island"],
                hand: vec!["Unsummon"],
                library: Some(vec![]),
                ..Spec::default()
            },
            Spec::default(),
            Spec::default(),
        ],
        Options::default(),
    );
    assert_eq!((d.game.turn_number(), lost(&d, P0)), (1, false), "the Angel stops the loss");
    // The Angel leaves; P0 draws nothing more: the earlier draw doesn't make P0 lose.
    let angel = d.find(P0, "Platinum Angel", true);
    d.cast(P0, "Unsummon", &[TargetChoice::Object(angel)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert!(!d.game.view(Audience::Omniscient).battlefield.iter().any(|o| o.id == angel), "the Angel left");
    d.pass_until(|g| g.turn_number() == 3 && g.step() == Some(Step::End));
    assert!(!lost(&d, P0), "no draw since the Angel left: checks at many priorities find nothing");
    // P0's next draw step, unprotected: P0 loses at the next check; the others play on.
    d.pass_until(|g| g.turn_number() == 4 && g.step() == Some(Step::PrecombatMain));
    assert!(lost(&d, P0), "a new draw from the empty library");
    assert!(!lost(&d, P1) && !lost(&d, P2));
    assert_eq!(d.game.outcome(), None);
}

/// CR: 704.5b, 104.3c, 103.8c
#[test]
fn an_empty_library_draw_loses_at_the_next_check_with_three_players() {
    let mut d = scenario_start_n(
        vec![Spec { library: Some(vec![]), ..Spec::default() }, Spec::default(), Spec::default()],
        Options::default(),
    );
    d.pass_until(|g| g.view(Audience::Omniscient).players[0].lost);
    assert_eq!(d.game.turn_number(), 1, "lost at the check after the first draw step's draw");
    let v = d.game.view(Audience::Omniscient);
    assert!(!v.players[1].lost && !v.players[2].lost);
    assert_eq!(d.game.outcome(), None);
}

/// CR: 510.4, 702.7b
#[test]
fn first_strike_kills_the_blocker_before_it_deals_damage() {
    let mut d = scenario(
        Spec { battlefield: vec!["Thalia, Guardian of Thraben"], ..Spec::default() },
        Spec { battlefield: vec!["Runeclaw Bear"], ..Spec::default() },
    );
    d.pass_until(|g| matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Declare(DeclareKind::Attackers))));
    let thalia = d.find(P0, "Thalia, Guardian of Thraben", true);
    d.answer(Response::Attack { attacker: thalia, defender: P1 });
    d.pass_until(|g| matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Declare(DeclareKind::Blockers))));
    let bear = d.find(P1, "Runeclaw Bear", true);
    d.answer(Response::Block { blocker: bear, attacker: thalia });
    d.pass_until(|g| g.step() == Some(Step::EndOfCombat));
    let v = d.game.view(Audience::Omniscient);
    assert!(v.battlefield.iter().any(|o| o.id == thalia), "Thalia survives");
    assert!(v.players[1].graveyard.len() == 1, "the Bear died in the first-strike step");
}
