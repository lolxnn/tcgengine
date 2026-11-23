//! K4 exit scenarios, part 3d: as-enters choices and copies (614.12a, 707.9b). Expected results
//! are the stress catalog's traces, confirmed by rulings.

use tcg_harness::{Driver, P0, P1, Spec, scenario};
use tcg_kernel::*;

fn pending(g: &Game, f: impl Fn(&DecisionKind) -> bool) -> bool {
    g.pending().is_some_and(|p| f(&p.kind))
}

fn in_graveyard(d: &Driver, p: PlayerId, name: &str) -> bool {
    d.game.view(Audience::Omniscient).players[p.0 as usize]
        .graveyard
        .iter()
        .any(|o| o.card.and_then(|c| d.game.db().get(c)).is_some_and(|x| x.name == name))
}

/// Phantasmal Image rulings (C7).
/// CR: 614.12a, 707.9b, 707.2, 603.2
#[test]
fn phantasmal_image_copies_with_exceptions() {
    let mut d = scenario(
        Spec { battlefield: vec!["Island", "Island"], hand: vec!["Phantasmal Image"], ..Spec::default() },
        Spec { battlefield: vec!["Siege Mastodon", "Mountain"], hand: vec!["Shock"], ..Spec::default() },
    );
    d.cast(P0, "Phantasmal Image", &[], vec![]);
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::YesNo { .. })));
    d.answer(Response::Bool(true)); // enter as a copy; the Mastodon is the only creature (609.3)
    d.pass_until(|g| g.stack_len() == 0);
    // The physical card is Phantasmal Image; its characteristics are the Mastodon's.
    let image = d.find(P0, "Phantasmal Image", true);
    assert_eq!(d.game.chars(image).unwrap().name, "Siege Mastodon");
    let c = d.game.chars(image).unwrap();
    assert_eq!((c.power, c.toughness), (Some(3), Some(5)));
    assert!(c.subtypes.contains(&"illusion".to_string()) && c.subtypes.contains(&"elephant".to_string()));
    // Targeted: it's sacrificed before the Shock resolves.
    d.answer(Response::Pass);
    d.cast(P1, "Shock", &[TargetChoice::Object(image)], vec![]);
    d.pass_until(|g| g.stack_len() == 1);
    assert!(in_graveyard(&d, P0, "Phantasmal Image"), "sacrificed by its granted trigger");
}

/// Pithing Needle rulings (C27).
/// CR: 614.12a, 602.5, 201.4
#[test]
fn pithing_needle_names_a_card() {
    let mut d = scenario(
        Spec {
            battlefield: vec!["Swamp", "Swamp", "Swamp"],
            hand: vec!["Pithing Needle"],
            graveyard: vec!["Reassembling Skeleton"],
            ..Spec::default()
        },
        Spec::default(),
    );
    d.cast(P0, "Pithing Needle", &[], vec![]);
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::ChooseNumber { reason: Reason::CardName { .. }, .. })));
    let skeleton = d.game.db().find("Reassembling Skeleton").unwrap();
    // The answer is an index into the names offered (201.4).
    let DecisionKind::ChooseNumber { reason: Reason::CardName { cards }, .. } = d.pending() else { unreachable!() };
    let i = cards.iter().position(|&c| c == skeleton).expect("Reassembling Skeleton is a card name");
    d.answer(Response::Number(i as u32));
    d.pass_until(|g| g.stack_len() == 0);
    let mut legal = Vec::new();
    d.game.legal(&mut legal);
    assert!(!legal.iter().any(|r| matches!(r, Response::Activate { .. })), "can't be activated, even in a graveyard");
    assert!(legal.iter().any(|r| matches!(r, Response::ActivateMana { .. })), "mana abilities are fine");
}

/// Harsh Judgment + Circle of Protection: Red + Shock in both orders (C14).
/// CR: 616.1, 616.1e, 615.7, 614.1
fn harsh_judgment(first: &str) -> (i64, i64) {
    let mut d = scenario(
        Spec {
            battlefield: vec!["Plains", "Plains", "Plains", "Plains", "Plains", "Circle of Protection: Red"],
            hand: vec!["Harsh Judgment"],
            ..Spec::default()
        },
        Spec { battlefield: vec!["Mountain"], hand: vec!["Shock"], ..Spec::default() },
    );
    d.cast(P0, "Harsh Judgment", &[], vec![]);
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::ChooseNumber { reason: Reason::ChooseColor, .. })));
    d.answer(Response::Number(3)); // red
    d.pass_until(|g| g.stack_len() == 0);
    d.answer(Response::Pass);
    d.cast(P1, "Shock", &[TargetChoice::Player(P0)], vec![]);
    d.answer(Response::Pass);
    let cop = d.find(P0, "Circle of Protection: Red", true);
    d.activate(cop);
    d.pay(vec![]);
    d.pass_until(|g| {
        pending(g, |k| matches!(k, DecisionKind::ChooseNumber { reason: Reason::Replacement { .. }, .. }))
    });
    let DecisionKind::ChooseNumber { reason: Reason::Replacement { sources }, .. } = d.pending() else {
        unreachable!()
    };
    let i = sources.iter().position(|s| d.game.chars(*s).is_some_and(|c| c.name == first)).unwrap();
    d.answer(Response::Number(i as u32));
    d.pass_until(|g| g.stack_len() == 0);
    (d.game.life(P0), d.game.life(P1))
}

#[test]
fn harsh_judgment_and_circle_in_either_order() {
    assert_eq!(harsh_judgment("Circle of Protection: Red"), (20, 20), "prevented");
    assert_eq!(harsh_judgment("Harsh Judgment"), (20, 18), "redirected; the shield stays unused");
}

/// A permanent copying a Room has both halves (709.5b) and its own unlocked designations: it
/// enters with neither unlocked (709.5d), and its controller may unlock either (709.5e).
/// XMage's RoomCardTest::testCopyOnBattlefield.
/// CR: 709.5b, 709.5d, 709.5e, 707.2
#[test]
fn a_copy_of_a_room_can_unlock_its_doors() {
    let mut d = scenario(
        Spec { battlefield: vec!["Island"; 5], hand: vec!["Clever Impersonator"], ..Spec::default() },
        Spec { battlefield: vec!["Bottomless Pool // Locker Room"], ..Spec::default() },
    );
    d.cast(P0, "Clever Impersonator", &[], vec![]);
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::YesNo { .. })));
    d.answer(Response::Bool(true)); // enter as a copy; the Room is the only nonland permanent (609.3)
    d.pass_until(|g| g.stack_len() == 0);
    let copy = d.find(P0, "Clever Impersonator", true);
    let mut l = Vec::new();
    d.game.legal(&mut l);
    assert!(l.contains(&Response::UnlockDoor { object: copy, half: 0 }), "{l:?}");
    d.answer(Response::UnlockDoor { object: copy, half: 0 });
    for _ in 0..30 {
        match d.pending() {
            DecisionKind::ManaAbilities | DecisionKind::Pay { .. } => d.pay(vec![]),
            DecisionKind::Priority if d.game.stack_len() > 0 => d.answer(Response::Pass),
            DecisionKind::Priority => break,
            _ => {
                let mut l = Vec::new();
                d.game.legal(&mut l);
                d.answer(l[0].clone());
            }
        }
    }
    assert_eq!(d.game.chars(copy).unwrap().name, "Bottomless Pool", "its own left door unlocked");
}

/// A copy's static abilities are the copied card's (707.2), and so are the abilities they
/// grant: Clever Impersonator copying Harmonic Sliver grants Harmonic Sliver's inline ability,
/// read from Harmonic Sliver's card, not its own (the kernel indexed Clever Impersonator's
/// abilities and panicked; found by XMage's PhyrexianMetamorphTest).
/// CR: 707.2, 613.1f
#[test]
fn a_copied_static_grants_the_copied_cards_ability() {
    let mut d = scenario(
        Spec { battlefield: vec!["Island"; 4], hand: vec!["Clever Impersonator"], ..Spec::default() },
        Spec { battlefield: vec!["Harmonic Sliver"], ..Spec::default() },
    );
    d.cast(P0, "Clever Impersonator", &[], vec![]);
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::YesNo { .. })));
    d.answer(Response::Bool(true)); // the Sliver is the only nonland permanent (609.3)
    for _ in 0..20 {
        match d.pending() {
            DecisionKind::Priority if d.game.stack_len() == 0 => break,
            DecisionKind::Priority => d.answer(Response::Pass),
            _ => {
                let mut l = Vec::new();
                d.game.legal(&mut l);
                d.answer(l[0].clone());
            }
        }
    }
    let copy = d.find(P0, "Clever Impersonator", true);
    let c = d.game.chars(copy).unwrap();
    assert_eq!(c.name, "Harmonic Sliver");
    assert!(c.abilities.len() >= 2, "its static and the ability it grants Slivers: {:?}", c.abilities);
}
