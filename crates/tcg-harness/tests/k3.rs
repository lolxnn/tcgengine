//! K3 exit scenarios (v0.5 §9.5, Q20): the projection, legality, costs, `Forbid`, first strike.
//! Expected results are the stress catalog's traces, confirmed by rulings.

use tcg_harness::{Driver, db};
use tcg_ir::CardType;
use tcg_kernel::*;

#[derive(Default)]
struct Spec<'a> {
    battlefield: Vec<&'a str>,
    hand: Vec<&'a str>,
    graveyard: Vec<&'a str>,
    /// No filler library (to test drawing from an empty library).
    empty_library: bool,
}

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);

fn scenario(p0: Spec, p1: Spec) -> Driver {
    let db = db();
    let id = |n: &str| db.find(n).unwrap_or_else(|| panic!("{n} not in the pool"));
    for n in p0.battlefield.iter().chain(&p1.battlefield).chain(&p0.hand).chain(&p1.hand) {
        assert!(db.support(id(n)).unwrap().is_ok(), "{n} is gated: {:?}", db.support(id(n)));
    }
    let side = |s: &Spec| PlayerSetup {
        deck: if s.empty_library { Vec::new() } else { (0..30).map(|_| id("Plains")).collect() },
        battlefield: s.battlefield.iter().map(|n| id(n)).collect(),
        hand: s.hand.iter().map(|n| id(n)).collect(),
        graveyard: s.graveyard.iter().map(|n| id(n)).collect(),
    };
    let setup = Setup { players: vec![side(&p0), side(&p1)], seed: 1, limits: Limits::default() };
    let mut d = Driver::start(db, setup);
    d.pass_until(|g| {
        g.step() == Some(Step::PrecombatMain) && matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Priority))
    });
    d
}

fn named(d: &Driver, p: PlayerId, name: &str) -> Chars {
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
        Spec { battlefield: vec!["Platinum Angel"], empty_library: true, ..Spec::default() },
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
