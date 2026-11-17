//! Scars of Mirrodin, last gaps: face-down exile, …

use tcg_harness::{P0, P1, Spec, scenario};
use tcg_kernel::*;

fn pending(g: &Game, f: impl Fn(&DecisionKind) -> bool) -> bool {
    g.pending().is_some_and(|p| f(&p.kind))
}

/// Exiled face down: no characteristics, hidden from the opponent, known to the player who
/// looked; turned face up when Clone Shell dies, and a creature card comes back.
/// CR: 406.3, 406.3a, 708.2
#[test]
fn face_down_exile_and_turning_face_up() {
    let mut d = scenario(
        Spec {
            battlefield: vec!["Mountain"; 6],
            hand: vec!["Clone Shell", "Shock"],
            library: Some(vec!["Runeclaw Bear"; 30]),
            ..Spec::default()
        },
        Spec::default(),
    );
    d.cast(P0, "Clone Shell", &[], vec![]);
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::ChooseObject { .. })));
    let DecisionKind::ChooseObject { from, .. } = d.pending() else { unreachable!() };
    d.answer(Response::Object(from[0]));
    // The other three: their order on the bottom.
    while pending(&d.game, |k| matches!(k, DecisionKind::ChooseObject { .. })) {
        let DecisionKind::ChooseObject { from, .. } = d.pending() else { unreachable!() };
        d.answer(Response::Object(from[0]));
    }
    d.pass_until(|g| g.stack_len() == 0);
    let exiled = |a: Audience, d: &tcg_harness::Driver| d.game.view(a).exile.first().cloned().expect("an exiled card");
    let mine = exiled(Audience::Player(P0), &d);
    let theirs = exiled(Audience::Player(P1), &d);
    assert!(mine.card.is_some(), "the player who looked knows it (406.3)");
    assert!(theirs.card.is_none(), "face down: hidden from the opponent");
    assert!(d.game.chars(mine.id).is_some_and(|c| c.name.is_empty() && c.types.is_empty()), "no characteristics");
    let shell = d.find(P0, "Clone Shell", true);
    d.cast(P0, "Shock", &[TargetChoice::Object(shell)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let v = d.game.view(Audience::Omniscient);
    assert!(v.exile.is_empty(), "turned face up and put onto the battlefield");
    assert!(
        v.battlefield
            .iter()
            .any(|o| d.game.chars(o.id).is_some_and(|c| c.name == "Runeclaw Bear" && c.controller == P0)),
        "the creature card comes back under its controller"
    );
}

fn my_main(d: &mut tcg_harness::Driver) {
    d.pass_until(|g| {
        g.active_player() == P0
            && g.step() == Some(Step::PrecombatMain)
            && g.stack_len() == 0
            && g.pending().is_some_and(|p| p.decider == P0 && matches!(p.kind, DecisionKind::Priority))
    });
}

fn activate_loyalty(d: &mut tcg_harness::Driver, pw: ObjectId, index: u16) {
    let mut legal = Vec::new();
    d.game.legal(&mut legal);
    let r = legal
        .into_iter()
        .find(|r| matches!(r, Response::Activate { source, ability, .. } if *source == pw && *ability == index))
        .expect("available");
    d.answer(r);
}

/// An emblem: an object in the command zone whose abilities work from there; Koth's grants
/// Mountains a damage ability.
/// CR: 114.1, 114.4, 606
#[test]
fn emblem_in_the_command_zone() {
    let mut d = scenario(
        Spec { battlefield: vec!["Mountain"; 4], hand: vec!["Koth of the Hammer"], ..Spec::default() },
        Spec::default(),
    );
    d.cast(P0, "Koth of the Hammer", &[], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let koth = d.find(P0, "Koth of the Hammer", true);
    let mountain = d.find(P0, "Mountain", true);
    for _ in 0..2 {
        activate_loyalty(&mut d, koth, 0);
        d.answer(Response::Target(TargetChoice::Object(mountain)));
        d.pay(vec![]);
        d.pass_until(|g| g.stack_len() == 0);
        // To the next turn of Koth's controller.
        d.pass_until(|g| g.active_player() == P1);
        my_main(&mut d);
    }
    activate_loyalty(&mut d, koth, 2);
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(d.game.view(Audience::Omniscient).command.len(), 1, "an emblem in the command zone");
    let mut legal = Vec::new();
    d.game.legal(&mut legal);
    let ping = legal
        .into_iter()
        .find(|r| matches!(r, Response::Activate { source, .. } if *source == mountain))
        .expect("Mountains have the emblem's ability");
    d.answer(ping);
    d.answer(Response::Target(TargetChoice::Player(P1)));
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(d.game.view(Audience::Omniscient).players[1].life, 19);
}

/// "Creatures can't be blocked this turn."
/// CR: 611.2c
#[test]
fn creatures_cant_be_blocked_this_turn() {
    let mut d = scenario(
        Spec {
            battlefield: [vec!["Runeclaw Bear"], vec!["Plains"; 3], vec!["Island"; 2]].concat(),
            hand: vec!["Venser, the Sojourner"],
            ..Spec::default()
        },
        Spec { battlefield: vec!["Siege Mastodon"], ..Spec::default() },
    );
    d.cast(P0, "Venser, the Sojourner", &[], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let venser = d.find(P0, "Venser, the Sojourner", true);
    activate_loyalty(&mut d, venser, 1);
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let bear = d.find(P0, "Runeclaw Bear", true);
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::Declare(DeclareKind::Attackers))));
    d.answer(Response::Attack { attacker: bear, defender: P1 });
    let mut legal = Vec::new();
    d.game.legal(&mut legal);
    if legal.contains(&Response::Done) {
        d.answer(Response::Done);
    }
    d.pass_until(|g| matches!(g.step(), Some(Step::DeclareBlockers | Step::CombatDamage | Step::EndOfCombat)));
    let mut legal = Vec::new();
    d.game.legal(&mut legal);
    assert!(!legal.iter().any(|r| matches!(r, Response::Block { .. })), "no blocks possible");
}

/// "Prevent the next 2 damage": a shield, used up across damage events.
/// CR: 615.7
#[test]
fn prevention_shield_keeps_its_remainder() {
    let mut d = scenario(
        Spec {
            battlefield: [vec!["Abuna Acolyte", "Rusted Sentinel"], vec!["Mountain"; 3]].concat(),
            hand: vec!["Arc Trail", "Shock"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let acolyte = d.find(P0, "Abuna Acolyte", true);
    let sentinel = d.find(P0, "Rusted Sentinel", true);
    let shield = {
        let mut legal = Vec::new();
        d.game.legal(&mut legal);
        legal
            .into_iter()
            .find(|r| matches!(r, Response::Activate { source, ability: 1, .. } if *source == acolyte))
            .expect("the 2-damage shield")
    };
    d.answer(shield);
    d.answer(Response::Target(TargetChoice::Object(sentinel)));
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    // Arc Trail: 2 to the opponent, 1 to the Sentinel (prevented; 1 left).
    d.cast(P0, "Arc Trail", &[TargetChoice::Player(P1), TargetChoice::Object(sentinel)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let damage = |d: &tcg_harness::Driver| {
        d.game.view(Audience::Omniscient).battlefield.iter().find(|o| o.id == sentinel).map(|o| o.damage)
    };
    assert_eq!(damage(&d), Some(0));
    // Shock: 2 to the Sentinel, 1 prevented, 1 dealt.
    d.cast(P0, "Shock", &[TargetChoice::Object(sentinel)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(damage(&d), Some(1), "the shield had 1 left");
}

fn legal_now(d: &tcg_harness::Driver) -> Vec<Response> {
    let mut out = Vec::new();
    d.game.legal(&mut out);
    out
}

/// Activate every mana ability of these sources, then spend what's offered until paid.
fn pay_with(d: &mut tcg_harness::Driver, sources: &[ObjectId]) {
    for &s in sources {
        let r = legal_now(d)
            .into_iter()
            .find(|r| matches!(r, Response::ActivateMana { source, .. } if *source == s))
            .unwrap_or_else(|| panic!("{s:?} has a mana ability: {:?}", legal_now(d)));
        d.answer(r);
        // A cost to choose (tap an untapped creature): the first offered.
        loop {
            match d.pending() {
                DecisionKind::ChooseObject { from, .. } => d.answer(Response::Object(from[0])),
                DecisionKind::Pay { .. } => {
                    // The spell's own payment: the mana abilities are done.
                    let Some(r) = legal_now(d).into_iter().find(|r| matches!(r, Response::PayPart(_))) else {
                        return;
                    };
                    d.answer(r);
                }
                _ => break,
            }
        }
    }
    if pending(&d.game, |k| matches!(k, DecisionKind::ManaAbilities)) {
        d.answer(Response::Done);
    }
}

/// "Spend this mana only to cast Myr spells": offered for a Myr, not for another artifact.
/// CR: 106.6
#[test]
fn restricted_mana() {
    let mut d = scenario(
        Spec {
            battlefield: vec!["Myr Reservoir", "Mountain", "Mountain", "Mountain", "Mountain"],
            hand: vec!["Rusted Sentinel", "Iron Myr"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let reservoir = d.find(P0, "Myr Reservoir", true);
    let m: Vec<ObjectId> = d
        .game
        .view(Audience::Omniscient)
        .battlefield
        .iter()
        .filter(|o| d.game.chars(o.id).is_some_and(|c| c.name == "Mountain"))
        .map(|o| o.id)
        .collect();
    let sentinel = d.find(P0, "Rusted Sentinel", false);
    d.answer(Response::Cast(sentinel));
    pay_with(&mut d, &[reservoir, m[0]]);
    let spend: Vec<Response> = legal_now(&d).into_iter().filter(|r| matches!(r, Response::Spend(_))).collect();
    assert_eq!(spend, vec![Response::Spend(3)], "only the red mana for a non-Myr artifact");
    d.answer(Response::Cancel);
    let myr = d.find(P0, "Iron Myr", false);
    d.answer(Response::Cast(myr));
    // Cancelling rolled the payment back (601.2, 734): the sources are untapped again.
    pay_with(&mut d, &[reservoir, m[0]]);
    while pending(&d.game, |k| matches!(k, DecisionKind::Pay { .. })) {
        let r = legal_now(&d).into_iter().find(|r| matches!(r, Response::Spend(_))).expect("mana for the Myr");
        d.answer(r);
    }
    d.pass_until(|g| g.stack_len() == 0);
    assert!(
        d.game
            .view(Audience::Omniscient)
            .battlefield
            .iter()
            .any(|o| o.id == myr || d.game.chars(o.id).is_some_and(|c| c.name == "Iron Myr"))
    );
}

/// Castability counts restricted mana only for what it may pay for.
/// CR: 106.6, 601.2f
#[test]
fn restricted_mana_and_castability() {
    let d = scenario(
        Spec {
            battlefield: vec!["Myr Reservoir", "Mountain"],
            hand: vec!["Rusted Sentinel", "Iron Myr"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let (sentinel, myr) = (d.find(P0, "Rusted Sentinel", false), d.find(P0, "Iron Myr", false));
    let legal = legal_now(&d);
    assert!(legal.contains(&Response::Cast(myr)), "{{C}}{{C}} for the Myr plus a Mountain");
    assert!(!legal.contains(&Response::Cast(sentinel)), "not enough mana that may pay for it");
}

/// A mana ability whose cost is tapping another creature (605.1a: still a mana ability).
/// CR: 605.1a, 106.6
#[test]
fn grand_architect_mana() {
    let mut d = scenario(
        Spec { battlefield: vec!["Grand Architect", "Island"], hand: vec!["Iron Myr"], ..Spec::default() },
        Spec::default(),
    );
    let architect = d.find(P0, "Grand Architect", true);
    let island = d.find(P0, "Island", true);
    let myr = d.find(P0, "Iron Myr", false);
    d.answer(Response::Cast(myr));
    pay_with(&mut d, &[architect, island]);
    while pending(&d.game, |k| matches!(k, DecisionKind::Pay { .. })) {
        let r = legal_now(&d).into_iter().find(|r| matches!(r, Response::Spend(_))).expect("mana for the artifact");
        d.answer(r);
    }
    d.pass_until(|g| g.stack_len() == 0);
    assert!(
        d.game
            .view(Audience::Omniscient)
            .battlefield
            .iter()
            .any(|o| d.game.chars(o.id).is_some_and(|c| c.name == "Iron Myr"))
    );
}

/// "Can block an additional creature each combat"; the blocker divides its damage among the
/// attackers it blocks.
/// CR: 509.1a, 510.1d
#[test]
fn block_an_additional_creature() {
    let mut d = scenario(
        Spec { battlefield: vec!["Siege Mastodon", "Echo Circlet", "Plains"], ..Spec::default() },
        Spec { battlefield: vec!["Runeclaw Bear", "Elite Vanguard"], ..Spec::default() },
    );
    let mastodon = d.find(P0, "Siege Mastodon", true);
    let circlet = d.find(P0, "Echo Circlet", true);
    let bear = d.find(P1, "Runeclaw Bear", true);
    let vanguard = d.find(P1, "Elite Vanguard", true);
    d.activate(circlet);
    d.answer(Response::Target(TargetChoice::Object(mastodon)));
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    d.pass_until(|g| {
        g.pending().is_some_and(|p| p.decider == P1 && matches!(p.kind, DecisionKind::Declare(DeclareKind::Attackers)))
    });
    d.answer(Response::Attack { attacker: bear, defender: P0 });
    d.answer(Response::Attack { attacker: vanguard, defender: P0 });
    if legal_now(&d).contains(&Response::Done) {
        d.answer(Response::Done);
    }
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::Declare(DeclareKind::Blockers))));
    d.answer(Response::Block { blocker: mastodon, attacker: bear });
    assert!(legal_now(&d).contains(&Response::Block { blocker: mastodon, attacker: vanguard }), "a second attacker");
    d.answer(Response::Block { blocker: mastodon, attacker: vanguard });
    if legal_now(&d).contains(&Response::Done) {
        d.answer(Response::Done);
    }
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::ChooseNumber { reason: Reason::CombatDamageTo(_), .. })));
    assert_eq!(d.decider(), P0, "the blocker's controller divides");
    d.answer(Response::Number(2));
    d.pass_until(|g| g.step() == Some(Step::EndOfCombat) || g.step() == Some(Step::PostcombatMain));
    let v = d.game.view(Audience::Omniscient);
    assert!(!v.battlefield.iter().any(|o| o.id == bear || o.id == vanguard), "2 to the Bear, 1 to the Vanguard");
    assert_eq!(v.battlefield.iter().find(|o| o.id == mastodon).map(|o| o.damage), Some(4));
}

/// "Players can't search libraries. Any player may pay {2} … to ignore this effect until end of
/// turn": a special action; the search finds nothing, then works after paying.
/// CR: 701.23, 116.2d
#[test]
fn cant_search_unless_paid() {
    let tutor = |d: &mut tcg_harness::Driver| {
        d.cast(P0, "Diabolic Tutor", &[], vec![]);
        d.pass_until(|g| g.stack_len() == 0 || pending(g, |k| matches!(k, DecisionKind::ChooseObject { .. })));
        let offered = match d.pending() {
            DecisionKind::ChooseObject { from, .. } => from.len(),
            _ => 0,
        };
        if offered > 0 {
            let DecisionKind::ChooseObject { from, .. } = d.pending() else { unreachable!() };
            d.answer(Response::Object(from[0]));
        }
        d.pass_until(|g| g.stack_len() == 0);
        offered
    };
    let mut d = scenario(
        Spec {
            battlefield: [vec!["Leonin Arbiter"], vec!["Swamp"; 10]].concat(),
            hand: vec!["Diabolic Tutor", "Diabolic Tutor"],
            ..Spec::default()
        },
        Spec::default(),
    );
    assert_eq!(tutor(&mut d), 0, "can't search: nothing found");
    let arbiter = d.find(P0, "Leonin Arbiter", true);
    let ignore = legal_now(&d)
        .into_iter()
        .find(|r| matches!(r, Response::Ignore { source, .. } if *source == arbiter))
        .expect("the special action");
    d.answer(ignore);
    d.pay(vec![]);
    assert!(!legal_now(&d).iter().any(|r| matches!(r, Response::Ignore { .. })), "already ignored");
    assert!(tutor(&mut d) > 0, "after paying, the search works");
}

/// "Copies that spell for each other Golem that spell could target. Each copy targets a
/// different one of those Golems."
/// CR: 707.10, 115.7
#[test]
fn copy_for_each_other_golem() {
    let mut d = scenario(
        Spec { battlefield: vec!["Mountain"; 6], hand: vec!["Precursor Golem", "Shock"], ..Spec::default() },
        Spec::default(),
    );
    d.cast(P0, "Precursor Golem", &[], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let golems = |d: &tcg_harness::Driver| -> Vec<ObjectId> {
        d.game
            .view(Audience::Omniscient)
            .battlefield
            .iter()
            .filter(|o| d.game.chars(o.id).is_some_and(|c| c.subtypes.iter().any(|s| s == "golem")))
            .map(|o| o.id)
            .collect()
    };
    let all = golems(&d);
    assert_eq!(all.len(), 3, "Precursor Golem and two tokens");
    d.cast(P0, "Shock", &[TargetChoice::Object(all[0])], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let v = d.game.view(Audience::Omniscient);
    for g in all {
        assert_eq!(v.battlefield.iter().find(|o| o.id == g).map(|o| o.damage), Some(2), "each Golem is shocked");
    }
}

/// "Target creature gets +X/+X until end of turn": the effect keeps X after the spell is gone.
/// CR: 611.2d, 107.3
#[test]
fn effect_keeps_x() {
    let mut d = scenario(
        Spec {
            battlefield: vec!["Runeclaw Bear", "Forest", "Forest", "Forest"],
            hand: vec!["Untamed Might"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let bear = d.find(P0, "Runeclaw Bear", true);
    let card = d.find(P0, "Untamed Might", false);
    d.answer(Response::Cast(card));
    d.answer(Response::Number(2));
    d.answer(Response::Target(TargetChoice::Object(bear)));
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let c = d.game.chars(bear).expect("bear");
    assert_eq!((c.power, c.toughness), (Some(4), Some(4)));
}
