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

/// Living weapon: the 0/0 Germ survives, because the Equipment is attached before state-based
/// actions are checked; it dies when the Equipment moves to another creature.
/// CR: 702.92a, 704.3, 704.5f
#[test]
fn living_weapon_germ_carries_its_equipment() {
    let mut d = scenario(
        Spec {
            battlefield: [vec!["Plains"; 4], vec!["Runeclaw Bear"]].concat(),
            hand: vec!["Flayer Husk"],
            ..Spec::default()
        },
        Spec::default(),
    );
    d.cast(P0, "Flayer Husk", &[], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let germ = d.find(P0, "Phyrexian Germ", true);
    let c = d.game.chars(germ).expect("the Germ survives");
    assert_eq!((c.power, c.toughness), (Some(1), Some(1)), "0/0 + the Husk's +1/+1");
    let husk = d.find(P0, "Flayer Husk", true);
    let bear = d.find(P0, "Runeclaw Bear", true);
    d.activate(husk);
    d.answer(Response::Target(TargetChoice::Object(bear)));
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let v = d.game.view(Audience::Omniscient);
    assert!(!v.battlefield.iter().any(|o| o.id == germ), "the Germ is 0/0 without it (704.5f)");
    assert_eq!(d.game.chars(bear).and_then(|c| c.power), Some(3));
}

fn can_attack(d: &mut tcg_harness::Driver, o: ObjectId) -> bool {
    let mut legal = Vec::new();
    d.game.legal(&mut legal);
    legal.iter().any(|r| matches!(r, Response::Attack { attacker, .. } if *attacker == o))
}

/// Defender stops attacks unless an effect lets the creature attack as though it didn't have
/// defender (Spire Serpent's metalcraft).
/// CR: 702.3b, 207.2c
#[test]
fn attacking_despite_defender() {
    let mut d =
        scenario(Spec { battlefield: vec!["Spire Serpent", "Memnite", "Memnite"], ..Spec::default() }, Spec::default());
    attackers(&mut d);
    let serpent = d.find(P0, "Spire Serpent", true);
    assert!(!can_attack(&mut d, serpent), "two artifacts: defender applies");
    let mut d = scenario(
        Spec { battlefield: vec!["Spire Serpent", "Memnite", "Memnite", "Memnite"], ..Spec::default() },
        Spec::default(),
    );
    attackers(&mut d);
    let serpent = d.find(P0, "Spire Serpent", true);
    assert!(can_attack(&mut d, serpent), "metalcraft: it may attack");
    assert_eq!(d.game.chars(serpent).and_then(|c| c.power), Some(5));
}

/// A permanent that can't have counters put on it gets none, from an effect or from infect.
/// CR: 122.1, 702.90c
#[test]
fn no_counters_on_melira_s_keepers() {
    let mut d = scenario(
        Spec { battlefield: vec!["Swamp"], hand: vec!["Virulent Wound"], ..Spec::default() },
        Spec { battlefield: vec!["Melira's Keepers"], ..Spec::default() },
    );
    let keepers = d.find(P1, "Melira's Keepers", true);
    d.cast(P0, "Virulent Wound", &[TargetChoice::Object(keepers)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let v = d.game.view(Audience::Omniscient);
    let o = v.battlefield.iter().find(|o| o.id == keepers).expect("still there");
    assert!(o.counters.is_empty(), "{:?}", o.counters);
    assert_eq!(d.game.chars(keepers).and_then(|c| c.toughness), Some(4));
}

/// "When this artifact is put into a graveyard from the battlefield, return it to its owner's
/// hand": the card in the graveyard is a new object (400.7), and that's the one returned.
/// CR: 400.7, 603.10a
#[test]
fn spine_of_ish_sah_returns_from_the_graveyard() {
    let mut d = scenario(
        Spec {
            battlefield: [vec!["Swamp"; 7], vec!["Forest"; 4]].concat(),
            hand: vec!["Spine of Ish Sah", "Creeping Corrosion"],
            ..Spec::default()
        },
        Spec { battlefield: vec!["Runeclaw Bear"], ..Spec::default() },
    );
    let bear = d.find(P1, "Runeclaw Bear", true);
    d.cast(P0, "Spine of Ish Sah", &[], vec![]);
    d.pass_until(|g| g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::ChooseTarget { .. })));
    d.answer(Response::Target(TargetChoice::Object(bear)));
    d.pass_until(|g| g.stack_len() == 0);
    let v = d.game.view(Audience::Omniscient);
    assert!(!v.battlefield.iter().any(|o| o.id == bear), "destroyed");
    d.cast(P0, "Creeping Corrosion", &[], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let v = d.game.view(Audience::Omniscient);
    let in_hand = v.players[0]
        .hand
        .iter()
        .any(|o| o.card.and_then(|c| d.game.db().get(c)).is_some_and(|c| c.name == "Spine of Ish Sah"));
    assert!(in_hand, "back in hand from the graveyard");
}

/// An ability may target its own source: only a spell or ability on the stack can't target
/// itself (Spine of Ish Sah's "destroy target permanent" may choose the Spine).
/// CR: 115.5
#[test]
fn an_ability_may_target_its_source() {
    let mut d = scenario(
        Spec { battlefield: vec!["Swamp"; 7], hand: vec!["Spine of Ish Sah"], ..Spec::default() },
        Spec::default(),
    );
    d.cast(P0, "Spine of Ish Sah", &[], vec![]);
    d.pass_until(|g| g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::ChooseTarget { .. })));
    let spine = d.find(P0, "Spine of Ish Sah", true);
    d.answer(Response::Target(TargetChoice::Object(spine)));
    d.pass_until(|g| g.stack_len() == 0);
    let v = d.game.view(Audience::Omniscient);
    assert!(!v.battlefield.iter().any(|o| o.id == spine), "it destroyed itself");
    assert!(
        v.players[0]
            .hand
            .iter()
            .any(|o| o.card.and_then(|c| d.game.db().get(c)).is_some_and(|c| c.name == "Spine of Ish Sah"))
    );
}

/// "If Blightsteel Colossus would be put into a graveyard from anywhere, … shuffle it into its
/// owner's library instead": the replacement functions in the hand too.
/// CR: 113.6b, 614.1a, 701.24
#[test]
fn a_replacement_from_anywhere() {
    let mut d = scenario(
        Spec { battlefield: vec!["Swamp"], hand: vec!["Horrifying Revelation"], ..Spec::default() },
        Spec { hand: vec!["Blightsteel Colossus"], ..Spec::default() },
    );
    let library = d.game.view(Audience::Omniscient).players[1].library;
    d.cast(P0, "Horrifying Revelation", &[TargetChoice::Player(P1)], vec![]);
    d.pass_until(|g| {
        g.stack_len() == 0 || g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::ChooseObject { .. }))
    });
    if let Some(DecisionKind::ChooseObject { from, .. }) = d.game.pending().map(|p| p.kind.clone()) {
        d.answer(Response::Object(from[0]));
    }
    d.pass_until(|g| g.stack_len() == 0);
    let v = d.game.view(Audience::Omniscient);
    let in_graveyard = |name: &str| {
        v.players[1].graveyard.iter().any(|o| o.card.and_then(|c| d.game.db().get(c)).is_some_and(|c| c.name == name))
    };
    let in_hand = v.players[1]
        .hand
        .iter()
        .any(|o| o.card.and_then(|c| d.game.db().get(c)).is_some_and(|c| c.name == "Blightsteel Colossus"));
    assert!(!in_graveyard("Blightsteel Colossus") && !in_hand, "discarded (or milled after), it's in the library");
    assert_eq!(v.players[1].library, library, "+1 from the Colossus, −1 milled");
}
