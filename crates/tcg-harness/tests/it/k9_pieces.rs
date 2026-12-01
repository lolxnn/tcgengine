//! K9 missing pieces built in order of the cards they unblock (docs/ROADMAP.md, "How work is
//! ordered"): each test is the piece's conformance check.

use tcg_harness::{Driver, P0, P1, Spec};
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

/// Play on until turn `until` begins. A yes/no decision of `who` is answered `yes` and recorded
/// with its turn; payments are made when possible; anything else takes the first legal answer.
fn play_until(d: &mut Driver, until: u32, who: PlayerId, yes: bool) -> Vec<u32> {
    let mut asked = Vec::new();
    for _ in 0..20_000 {
        if d.game.turn_number() >= until {
            break;
        }
        let Some(p) = d.game.pending() else { break };
        let l = legal(d);
        let r = match &p.kind {
            DecisionKind::YesNo { .. } if p.decider == who => {
                asked.push(d.game.turn_number());
                Response::Bool(yes)
            }
            DecisionKind::Priority => Response::Pass,
            _ => l
                .iter()
                .find(|r| matches!(r, Response::PayPart(_) | Response::Spend(_)))
                .cloned()
                .unwrap_or_else(|| l[0].clone()),
        };
        d.answer(r);
    }
    asked
}

const ECHOER: &str = r#"(card "Echoer" (cost {0}) (types creature) (pt 2 2) (keyword echo (cost {G})))"#;

/// Echo: the first upkeep of its controller after it entered asks for the echo cost; paid, it
/// stays and isn't asked again.
/// CR: 702.30a
#[test]
fn echo_paid_once() {
    let mut d = tcg_harness::scenario_with(
        cards(ECHOER),
        Spec { battlefield: vec!["Forest", "Forest"], hand: vec!["Echoer"], ..Spec::default() },
        Spec::default(),
    );
    d.cast(P0, "Echoer", &[], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let asked = play_until(&mut d, 8, P0, true);
    assert_eq!(asked, vec![3], "asked at P0's next upkeep (turn 3) only");
    assert!(named(&d, "Echoer").is_some(), "paid: it stays");
}

/// Echo unpaid: sacrificed at the next upkeep.
/// CR: 702.30a
#[test]
fn echo_unpaid_sacrificed() {
    let mut d = tcg_harness::scenario_with(
        cards(ECHOER),
        Spec { battlefield: vec!["Forest", "Forest"], hand: vec!["Echoer"], ..Spec::default() },
        Spec::default(),
    );
    d.cast(P0, "Echoer", &[], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let asked = play_until(&mut d, 4, P0, false);
    assert_eq!(asked, vec![3]);
    assert!(named(&d, "Echoer").is_none(), "not paid: sacrificed");
}

/// Echo after a change of control: the echo creature, stolen for good by the other player on
/// their turn, came under their control since the beginning of their last upkeep (that turn's,
/// before the steal), so their next upkeep asks them; its first controller isn't asked.
/// CR: 702.30a
#[test]
fn echo_after_control_change() {
    let src = format!(
        "{ECHOER}\n{}",
        r#"(card "Steal" (cost {0}) (types sorcery)
  (spell (target t (permanents (and creature (not (controlled-by you)))))
    (effect :forever (affect t (control you)))))"#
    );
    let mut d = tcg_harness::scenario_with(
        cards(&src),
        Spec { hand: vec!["Echoer"], ..Spec::default() },
        Spec { battlefield: vec!["Forest"], hand: vec!["Steal"], ..Spec::default() },
    );
    d.cast(P0, "Echoer", &[], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    // Turn 2 is P1's: steal it in their main phase.
    d.pass_until(|g| {
        g.active_player() == P1
            && g.step() == Some(Step::PrecombatMain)
            && g.pending().is_some_and(|p| p.decider == P1 && matches!(p.kind, DecisionKind::Priority))
    });
    let echoer = named(&d, "Echoer").unwrap();
    d.cast(P1, "Steal", &[TargetChoice::Object(echoer)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(d.game.chars(echoer).unwrap().controller, P1);
    let mut asked = Vec::new();
    for _ in 0..20_000 {
        if d.game.turn_number() >= 5 {
            break;
        }
        let Some(p) = d.game.pending() else { break };
        let l = legal(&d);
        let r = match &p.kind {
            DecisionKind::YesNo { .. } => {
                asked.push((p.decider, d.game.turn_number()));
                Response::Bool(true)
            }
            DecisionKind::Priority => Response::Pass,
            _ => l
                .iter()
                .find(|r| matches!(r, Response::PayPart(_) | Response::Spend(_)))
                .cloned()
                .unwrap_or_else(|| l[0].clone()),
        };
        d.answer(r);
    }
    assert_eq!(asked, vec![(P1, 4)], "P1 at their next upkeep; P0 not on turn 3");
    assert!(named(&d, "Echoer").is_some(), "P1 paid");
}

/// Connive: draw, then discard; a +1/+1 counter only for a nonland card discarded. Connive 2
/// with one land and one nonland discarded: one counter.
/// CR: 701.50a, 701.50d
#[test]
fn connive() {
    let src = r#"(card "Schemer" (cost {0}) (types creature) (pt 1 1)
  (activated (cost) (connive this 1)))
(card "Big Schemer" (cost {0}) (types creature) (pt 1 1)
  (activated (cost) (connive this 2)))"#;
    for (name, hand, library, counters) in [
        ("Schemer", vec!["Grizzly Bears"], vec!["Plains"; 10], 1),
        ("Schemer", vec!["Plains"], vec!["Plains"; 10], 0),
        ("Big Schemer", vec!["Plains", "Grizzly Bears"], vec!["Plains"; 10], 1),
    ] {
        let mut d = tcg_harness::scenario_with(
            cards(src),
            Spec { battlefield: vec![name], hand: hand.clone(), library: Some(library), ..Spec::default() },
            Spec::default(),
        );
        let s = named(&d, name).unwrap();
        let before = d.game.view(Audience::Omniscient).players[0].hand.len();
        let act = legal(&d).into_iter().find(|r| matches!(r, Response::Activate { .. })).expect("activate");
        d.answer(act);
        // Discard the hand's starting cards, not the drawn ones (Plains).
        let keep: Vec<ObjectId> = d.game.view(Audience::Omniscient).players[0].hand.iter().map(|o| o.id).collect();
        for _ in 0..200 {
            let Some(p) = d.game.pending() else { break };
            if matches!(p.kind, DecisionKind::Priority) && d.game.stack_len() == 0 {
                break;
            }
            let l = legal(&d);
            let r = match &p.kind {
                DecisionKind::ChooseObject { .. } => l
                    .iter()
                    .find(|r| {
                        matches!(r, Response::Object(o) if keep.contains(o) && {
                            let n = &d.game.chars(*o).unwrap().name;
                            hand.contains(&n.as_str())
                        })
                    })
                    .cloned()
                    .unwrap_or_else(|| l[0].clone()),
                DecisionKind::Priority => Response::Pass,
                _ => l[0].clone(),
            };
            d.answer(r);
        }
        let v = d.game.view(Audience::Omniscient);
        let c = v.battlefield.iter().find(|o| o.id == s).unwrap().counters.iter().map(|c| c.1).sum::<u32>();
        assert_eq!(c, counters, "{name} discarding {hand:?}");
        assert_eq!(v.players[0].hand.len(), before, "{name}: drew and discarded as many");
    }
}

/// Energy: "you get {E}{E}" puts energy counters on the player; "Pay {E}" removes one and is
/// payable only while they have one; an optional {E}{E} payment ("you may pay … If you do")
/// can't be made with fewer.
/// CR: 107.14, 122.1
#[test]
fn energy() {
    let src = r#"(card "Charger" (cost {0}) (types creature) (pt 1 1)
  (triggered (enters _ (is this)) (put-counters you energy 2))
  (activated (cost (pay-energy 1)) (effect :end-of-turn (affect this (modify-pt 1 1)))))
(card "Spender" (cost {0}) (types sorcery)
  (spell (as paid (pay (cost (pay-energy 2)) :by you :optional)) (if paid (gain-life you 5))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { hand: vec!["Charger", "Spender"], ..Spec::default() },
        Spec::default(),
    );
    let energy = |d: &Driver| {
        d.game.view(Audience::Omniscient).players[0].counters.iter().find(|c| c.0 == "energy").map_or(0, |c| c.1)
    };
    d.cast(P0, "Charger", &[], vec![]);
    d.pass_until(|g| g.stack_len() == 0 && g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Priority)));
    assert_eq!(energy(&d), 2, "you get {{E}}{{E}}");
    let charger = named(&d, "Charger").unwrap();
    let activate = |d: &Driver| legal(d).into_iter().find(|r| matches!(r, Response::Activate { .. }));
    for _ in 0..2 {
        d.answer(activate(&d).expect("payable"));
        while d.game.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Pay { .. })) {
            let part = legal(&d).into_iter().find(|r| matches!(r, Response::PayPart(_))).expect("pay {E}");
            d.answer(part);
        }
        d.pass_until(|g| g.stack_len() == 0 && g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Priority)));
    }
    assert_eq!(energy(&d), 0);
    assert_eq!(d.game.chars(charger).unwrap().power, Some(3));
    assert!(activate(&d).is_none(), "no energy: not payable");
    // With no energy, the optional {E}{E} can't be paid: no life.
    d.cast(P0, "Spender", &[], vec![]);
    for _ in 0..50 {
        let Some(p) = d.game.pending() else { break };
        if d.game.stack_len() == 0 && matches!(p.kind, DecisionKind::Priority) {
            break;
        }
        let l = legal(&d);
        let r =
            l.iter().find(|r| matches!(r, Response::Bool(true))).cloned().unwrap_or_else(|| {
                if matches!(p.kind, DecisionKind::Priority) { Response::Pass } else { l[0].clone() }
            });
        d.answer(r);
    }
    assert_eq!(d.game.life(P0), 20, "unpayable {{E}}{{E}}");
}

/// "Whenever this is dealt damage" by two blockers at once triggers once, for the total
/// (owner decision 2026-11-23; Screaming Nemesis, Dromad Purebred rulings); a pattern that binds
/// the source ("whenever a source deals damage to this") triggers once per source.
/// CR: 603.2c, 510.2
#[test]
fn dealt_damage_by_several_sources_at_once() {
    let src = r#"(card "Sponge" (cost {0}) (types creature) (pt 1 9)
  (triggered (dealt-damage :to-object (_ (is this)) :amount n) (gain-life you n))
  (triggered (dealt-damage :source (_ any) :to-object (_ (is this))) (draw you 1)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Sponge"], ..Spec::default() },
        Spec { battlefield: vec!["Runeclaw Bear", "Elite Vanguard"], ..Spec::default() },
    );
    let sponge = named(&d, "Sponge").unwrap();
    let blockers: Vec<ObjectId> =
        d.game.battlefield().iter().copied().filter(|&o| d.game.chars(o).is_some_and(|c| c.controller == P1)).collect();
    let hand = |d: &Driver| d.game.view(Audience::Omniscient).players[0].hand.len();
    d.pass_until(|g| matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Declare(DeclareKind::Attackers))));
    let before = hand(&d);
    d.answer(Response::Attack { attacker: sponge, defender: P1 });
    if legal(&d).contains(&Response::Done) {
        d.answer(Response::Done);
    }
    d.pass_until(|g| matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Declare(DeclareKind::Blockers))));
    for &b in &blockers {
        d.answer(Response::Block { blocker: b, attacker: sponge });
    }
    if legal(&d).contains(&Response::Done) {
        d.answer(Response::Done);
    }
    d.pass_until(|g| {
        g.step() == Some(Step::EndOfCombat)
            || g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::ChooseNumber { .. }))
    });
    while let Some(DecisionKind::ChooseNumber { max, .. }) = d.game.pending().map(|p| p.kind.clone()) {
        d.answer(Response::Number(max));
    }
    d.pass_until(|g| g.step() == Some(Step::EndOfCombat));
    assert_eq!(d.game.life(P0), 24, "2 + 2 damage at once: one trigger gaining 4");
    assert_eq!(hand(&d), before + 2, "per source: two draws");
}

/// "Each creature deals 1 damage to its controller" (Rakdos Charm) is one simultaneous event
/// (608.2e, `together`): a player damaged by two of their creatures is dealt damage once.
/// CR: 608.2e, 603.2c
#[test]
fn each_creature_deals_damage_at_once() {
    let src = r#"(card "Backlash" (cost {0}) (types sorcery)
  (spell (together (for-each c (permanents creature) (damage c 1 (controller-of c))))))
(card "Witness" (cost {0}) (types enchantment)
  (triggered (dealt-damage :to-player (_ you) :amount n) (draw you n) (gain-life you 10)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Witness", "Runeclaw Bear", "Elite Vanguard"],
            hand: vec!["Backlash"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let before = d.game.view(Audience::Omniscient).players[0].hand.len();
    d.cast(P0, "Backlash", &[], vec![]);
    d.pass_until(|g| g.stack_len() == 0 && g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Priority)));
    assert_eq!(d.game.life(P0), 28, "2 damage, one trigger: +10 once");
    assert_eq!(d.game.view(Audience::Omniscient).players[0].hand.len(), before - 1 + 2, "drew the total, 2");
}

/// "Pay X {E}" in an activation cost: X is announced (at most the energy the player has), then
/// that much energy is paid. (X once stayed 0: no mana {X} to announce it.)
/// CR: 602.2b, 107.14, 107.3a
#[test]
fn pay_x_energy_announces_x() {
    let src = r#"(card "Battery" (cost {0}) (types artifact)
  (triggered (enters _ (is this)) (put-counters you energy 5))
  (activated (cost (pay-energy x)) (gain-life you x)))"#;
    let mut d =
        tcg_harness::scenario_with(cards(src), Spec { hand: vec!["Battery"], ..Spec::default() }, Spec::default());
    d.cast(P0, "Battery", &[], vec![]);
    d.pass_until(|g| g.stack_len() == 0 && g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Priority)));
    let act = legal(&d).into_iter().find(|r| matches!(r, Response::Activate { .. })).expect("activate");
    d.answer(act);
    let Some(DecisionKind::ChooseNumber { max, .. }) = d.game.pending().map(|p| p.kind.clone()) else {
        panic!("X is announced: {:?}", d.game.pending())
    };
    assert_eq!(max, 5, "at most the energy you have");
    d.answer(Response::Number(3));
    while d.game.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Pay { .. })) {
        let part = legal(&d).into_iter().find(|r| matches!(r, Response::PayPart(_))).expect("pay");
        d.answer(part);
    }
    d.pass_until(|g| g.stack_len() == 0 && g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Priority)));
    assert_eq!(d.game.life(P0), 23);
    let e = d.game.view(Audience::Omniscient).players[0].counters.iter().find(|c| c.0 == "energy").map_or(0, |c| c.1);
    assert_eq!(e, 2);
}

/// 611.2c: an effect from a resolved spell that changes the rules ("creatures without flying
/// can't block this turn") also applies to creatures that arrive later (The Motherlode's ruling).
/// CR: 611.2c
#[test]
fn rule_effect_applies_to_later_objects() {
    let src = r#"(card "Falter Test" (cost {0}) (types sorcery)
  (spell (effect :end-of-turn (affect (permanents (and creature (not (has flying)))) (cant-block)))))
(card "Gift Bear" (cost {0}) (types sorcery)
  (spell (target p (opponents))
    (create-tokens 1 (token "Bear" (types creature) (subtypes bear) (colors green) (pt 2 2)) :under p)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Grizzly Bears"], hand: vec!["Falter Test", "Gift Bear"], ..Spec::default() },
        Spec::default(),
    );
    for (s, t) in [("Falter Test", vec![]), ("Gift Bear", vec![TargetChoice::Player(tcg_harness::P1)])] {
        d.cast(P0, s, &t, vec![]);
        d.pass_until(|g| g.stack_len() == 0 && g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Priority)));
    }
    let token = d
        .game
        .battlefield()
        .iter()
        .copied()
        .find(|&o| d.game.chars(o).is_some_and(|c| c.name == "Bear" && c.controller == P1))
        .expect("P1's token");
    let bears = named(&d, "Grizzly Bears").unwrap();
    d.pass_until(|g| matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Declare(DeclareKind::Attackers))));
    d.answer(Response::Attack { attacker: bears, defender: P1 });
    if legal(&d).contains(&Response::Done) {
        d.answer(Response::Done);
    }
    d.pass_until(|g| matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Declare(DeclareKind::Blockers))));
    assert!(
        !legal(&d).iter().any(|r| matches!(r, Response::Block { blocker, .. } if *blocker == token)),
        "the token arrived after the effect began and still can't block"
    );
}

/// "Whenever you get one or more {E}" triggers on energy counters put on you, with the amount;
/// "if you would get one or more {E}, you get twice that many instead" replaces the event.
/// CR: 122.1, 107.14, 614.1a
#[test]
fn player_counters_put() {
    let src = r#"(card "Charge Up" (cost {0}) (types sorcery) (spell (put-counters you energy 2)))
(card "Doubler" (cost {0}) (types enchantment)
  (static (replace (player-counters-put you :kind energy :amount n) (modify (amount (* n 2))))))
(card "Witness" (cost {0}) (types enchantment)
  (triggered (player-counters-put you :kind energy :amount n) (gain-life you n)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Doubler", "Witness"], hand: vec!["Charge Up"], ..Spec::default() },
        Spec::default(),
    );
    d.cast(P0, "Charge Up", &[], vec![]);
    d.pass_until(|g| g.stack_len() == 0 && g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Priority)));
    let e = d.game.view(Audience::Omniscient).players[0].counters.iter().find(|c| c.0 == "energy").map_or(0, |c| c.1);
    assert_eq!(e, 4, "doubled");
    assert_eq!(d.game.life(P0), 24, "the trigger saw the 4 put");
}

/// "Whenever a creature you control connives" (701.50f): one trigger per connive, naming the
/// creature; an opponent's creature conniving doesn't trigger it.
/// CR: 701.50f
#[test]
fn connives_trigger() {
    let src = r#"(card "Schemer" (cost {0}) (types creature) (pt 1 1)
  (activated (cost) (connive this 1)))
(card "Glory Test" (cost {0}) (types enchantment)
  (triggered (performs x (and creature (controlled-by you)) :action connive) (put-counters x +1/+1 1)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Schemer", "Glory Test"], hand: vec!["Plains"], ..Spec::default() },
        Spec { battlefield: vec!["Glory Test"], ..Spec::default() },
    );
    let s = named(&d, "Schemer").unwrap();
    let act = legal(&d).into_iter().find(|r| matches!(r, Response::Activate { .. })).expect("activate");
    d.answer(act);
    for _ in 0..200 {
        let Some(p) = d.game.pending() else { break };
        if matches!(p.kind, DecisionKind::Priority) && d.game.stack_len() == 0 {
            break;
        }
        let l = legal(&d);
        d.answer(if matches!(p.kind, DecisionKind::Priority) { Response::Pass } else { l[0].clone() });
    }
    // Discarded a land (the hand is Plains): no connive counter; one from P0's Glory Test only.
    let v = d.game.view(Audience::Omniscient);
    let c = v.battlefield.iter().find(|o| o.id == s).unwrap().counters.iter().map(|c| c.1).sum::<u32>();
    assert_eq!(c, 1, "P0's enchantment triggered once; P1's didn't");
}

/// A mana ability with a mana cost is offered only if the mana on hand could pay it: mana that
/// can be spent only on Myr (Myr Reservoir) doesn't pay Mossfire Valley's {1}.
/// CR: 106.6, 605.3a
#[test]
fn restricted_mana_doesnt_pay_a_mana_ability() {
    let mut d = tcg_harness::scenario(
        Spec { battlefield: vec!["Myr Reservoir", "Mossfire Valley"], ..Spec::default() },
        Spec::default(),
    );
    let reservoir = d.find(P0, "Myr Reservoir", true);
    let valley = d.find(P0, "Mossfire Valley", true);
    let offers = |d: &Driver, o: ObjectId| {
        legal(d).iter().any(|r| matches!(r, Response::ActivateMana { source, .. } if *source == o))
    };
    assert!(!offers(&d, valley), "no mana to pay {{1}}");
    let tap = legal(&d)
        .into_iter()
        .find(|r| matches!(r, Response::ActivateMana { source, .. } if *source == reservoir))
        .expect("Reservoir");
    d.answer(tap);
    assert!(!offers(&d, valley), "{{C}}{{C}} only for Myr can't pay Mossfire Valley's {{1}}");
}

const SLEEPER: &str = r#"(card "Sleeper" (cost {5}{G}) (types creature) (pt 4 4) (keyword suspend 2 (cost {G})))"#;

fn time_counters(d: &Driver, o: ObjectId) -> Option<u32> {
    let v = d.game.view(Audience::Omniscient);
    v.exile.iter().find(|x| x.id == o).map(|x| x.counters.iter().filter(|c| c.0 == "time").map(|c| c.1).sum())
}

/// Suspend: a special action from hand when the card could be cast (a creature: main phase,
/// empty stack), paying the suspend cost: exiled with N time counters. A counter comes off at each
/// of the owner's upkeeps; when the last is removed the owner may cast it free, and the creature
/// has haste.
/// CR: 702.62a, 702.62b, 116.2f
#[test]
fn suspend() {
    let mut d = tcg_harness::scenario_with(
        cards(SLEEPER),
        Spec { battlefield: vec!["Forest"], hand: vec!["Sleeper"], ..Spec::default() },
        Spec::default(),
    );
    let card = d.find(P0, "Sleeper", false);
    let act = legal(&d)
        .into_iter()
        .find(|r| matches!(r, Response::Activate { source, .. } if *source == card))
        .expect("suspend offered");
    d.answer(act);
    while d.game.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Pay { .. } | DecisionKind::ManaAbilities)) {
        let l = legal(&d);
        let r = l
            .iter()
            .find(|r| matches!(r, Response::ActivateMana { .. } | Response::Spend(_) | Response::PayPart(_)))
            .cloned()
            .unwrap_or(Response::Done);
        d.answer(r);
    }
    let exiled = d
        .game
        .view(Audience::Omniscient)
        .exile
        .iter()
        .find(|x| x.card.and_then(|c| d.game.db().get(c)).is_some_and(|c| c.name == "Sleeper"))
        .map(|x| x.id)
        .expect("exiled");
    assert_eq!(time_counters(&d, exiled), Some(2), "two time counters, without the stack");
    assert_eq!(d.game.stack_len(), 0);
    // Turn 3 (P0's upkeep): one comes off.
    d.pass_until(|g| g.turn_number() == 3 && g.step() == Some(Step::Draw));
    assert_eq!(time_counters(&d, exiled), Some(1));
    // Turn 5: the last comes off: cast it, free; it has haste.
    let mut asked = false;
    for _ in 0..2000 {
        if d.game.turn_number() == 5 && d.game.step() == Some(Step::PrecombatMain) && d.game.stack_len() == 0 {
            break;
        }
        let Some(p) = d.game.pending() else { break };
        let l = legal(&d);
        let r = match &p.kind {
            DecisionKind::YesNo { .. } if d.game.turn_number() == 5 => {
                asked = true;
                Response::Bool(true)
            }
            DecisionKind::Priority => Response::Pass,
            _ => l[0].clone(),
        };
        d.answer(r);
    }
    assert!(asked, "may cast it");
    let sleeper = named(&d, "Sleeper").expect("on the battlefield");
    assert!(d.game.chars(sleeper).unwrap().has("haste"), "haste");
}

/// Suspend follows the card's timing: a creature card can't be suspended on another player's
/// turn (702.62a: "if you could begin to cast this card").
/// CR: 702.62a, 702.62c
#[test]
fn suspend_timing() {
    let mut d = tcg_harness::scenario_with(
        cards(SLEEPER),
        Spec { battlefield: vec!["Forest"], hand: vec!["Sleeper"], ..Spec::default() },
        Spec::default(),
    );
    let card = d.find(P0, "Sleeper", false);
    d.pass_until(|g| {
        g.active_player() == P1
            && g.pending().is_some_and(|p| p.decider == P0 && matches!(p.kind, DecisionKind::Priority))
    });
    assert!(
        !legal(&d).iter().any(|r| matches!(r, Response::Activate { source, .. } if *source == card)),
        "not on P1's turn"
    );
}

/// "Search target opponent's library": you search and choose, not the opponent (701.23;
/// Praetor's Grasp once had the library's owner choose).
/// CR: 701.23, 701.23a
#[test]
fn search_an_opponents_library() {
    let mut d = tcg_harness::scenario(
        Spec { battlefield: vec!["Swamp", "Swamp", "Swamp"], hand: vec!["Praetor's Grasp"], ..Spec::default() },
        Spec::default(),
    );
    d.cast(P0, "Praetor's Grasp", &[TargetChoice::Player(P1)], vec![]);
    for _ in 0..50 {
        let Some(p) = d.game.pending() else { break };
        if let DecisionKind::ChooseObject { .. } = p.kind {
            assert_eq!(p.decider, P0, "the caster searches");
            return;
        }
        let l = legal(&d);
        d.answer(if matches!(p.kind, DecisionKind::Priority) { Response::Pass } else { l[0].clone() });
    }
    panic!("no search choice");
}

const SEER: &str = r#"(card "Seer" (cost {3}{U}) (types instant) (spell (draw you 2)) (keyword foretell (cost {U})))"#;

/// Foretell: during your turn, pay {2} and exile the card face down (a special action; the
/// opponent doesn't learn it). Not castable that turn; from a later turn, castable for its
/// foretell cost, at its normal timing (an instant: on the opponent's turn too).
/// CR: 702.143a, 702.143b, 702.143c
#[test]
fn foretell() {
    let mut d = tcg_harness::scenario_with(
        cards(SEER),
        Spec { battlefield: vec!["Island", "Island", "Island"], hand: vec!["Seer"], ..Spec::default() },
        Spec::default(),
    );
    let card = d.find(P0, "Seer", false);
    let act = legal(&d)
        .into_iter()
        .find(|r| matches!(r, Response::Activate { source, .. } if *source == card))
        .expect("foretell offered");
    d.answer(act);
    d.pay(vec![]);
    assert_eq!(d.game.stack_len(), 0, "no stack");
    let seen_by = |d: &Driver, a: Audience| {
        d.game.view(a).exile.iter().any(|x| x.card.and_then(|c| d.game.db().get(c)).is_some_and(|c| c.name == "Seer"))
    };
    assert!(seen_by(&d, Audience::Player(P0)), "its owner may look at it");
    assert!(!seen_by(&d, Audience::Player(P1)), "face down to the opponent");
    let exiled = d
        .game
        .view(Audience::Omniscient)
        .exile
        .iter()
        .find(|x| x.card.and_then(|c| d.game.db().get(c)).is_some_and(|c| c.name == "Seer"))
        .map(|x| x.id)
        .unwrap();
    assert!(!legal(&d).contains(&Response::Cast(exiled)), "not the turn it was foretold");
    // P1's turn 2: an instant, castable for {U}.
    d.pass_until(|g| {
        g.active_player() == P1 && g.step() == Some(Step::PrecombatMain) && g.pending().is_some_and(|p| p.decider == P0)
    });
    assert!(legal(&d).contains(&Response::Cast(exiled)), "castable on a later turn, at instant timing");
    let hand = d.game.view(Audience::Omniscient).players[0].hand.len();
    d.answer(Response::Cast(exiled));
    for _ in 0..50 {
        let Some(p) = d.game.pending() else { break };
        if d.game.stack_len() == 0 && matches!(p.kind, DecisionKind::Priority) {
            break;
        }
        let l = legal(&d);
        let r = match p.kind {
            DecisionKind::Priority => Response::Pass,
            _ => l
                .iter()
                .find(|r| matches!(r, Response::ActivateMana { .. } | Response::Spend(_) | Response::PayPart(_)))
                .cloned()
                .unwrap_or_else(|| l[0].clone()),
        };
        d.answer(r);
    }
    assert_eq!(d.game.view(Audience::Omniscient).players[0].hand.len(), hand + 2, "drew two");
}

/// A spell that targets the same creature twice (one per "target", 115.3) makes it become the
/// target once: a "becomes the target" trigger fires once (Heroic, Unsettled Mariner rulings).
/// CR: 115.3, 603.2c
#[test]
fn targeted_twice_by_one_spell_triggers_once() {
    let src = r#"(card "Twin Boost" (cost {0}) (types sorcery)
  (spell (target a (permanents creature)) (target b (permanents creature))
    (put-counters a +1/+1 1) (put-counters b +1/+1 1)))
(card "Watcher" (cost {0}) (types enchantment)
  (triggered (becomes-target _ (controlled-by you)) (gain-life you 1)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Watcher", "Runeclaw Bear"], hand: vec!["Twin Boost"], ..Spec::default() },
        Spec::default(),
    );
    let bear = named(&d, "Runeclaw Bear").unwrap();
    d.cast(P0, "Twin Boost", &[TargetChoice::Object(bear), TargetChoice::Object(bear)], vec![]);
    d.pass_until(|g| g.stack_len() == 0 && g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Priority)));
    assert_eq!(d.game.life(P0), 21, "one trigger");
    assert_eq!(d.game.chars(bear).unwrap().power, Some(4), "two counters");
}

/// An alternative cost with X (a foretell cost {X}{W} on a card whose mana cost has none)
/// announces X as the spell is cast (601.2b, 107.3; Starnheim Unleashed's ruling).
/// CR: 601.2b, 107.3, 702.143a
#[test]
fn x_in_an_alternative_cost_is_announced() {
    let src =
        r#"(card "Foreseer" (cost {2}{W}) (types sorcery) (spell (gain-life you x)) (keyword foretell (cost {X}{W})))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Plains", "Plains", "Plains", "Plains", "Plains"],
            hand: vec!["Foreseer"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let card = d.find(P0, "Foreseer", false);
    let act =
        legal(&d).into_iter().find(|r| matches!(r, Response::Activate { source, .. } if *source == card)).unwrap();
    d.answer(act);
    d.pay(vec![]);
    let exiled = d
        .game
        .view(Audience::Omniscient)
        .exile
        .iter()
        .find(|x| x.card.and_then(|c| d.game.db().get(c)).is_some_and(|c| c.name == "Foreseer"))
        .map(|x| x.id)
        .unwrap();
    d.pass_until(|g| {
        g.turn_number() == 3
            && g.step() == Some(Step::PrecombatMain)
            && g.stack_len() == 0
            && g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Priority))
    });
    d.answer(Response::Cast(exiled));
    let mut asked = None;
    for _ in 0..60 {
        let Some(p) = d.game.pending() else { break };
        if d.game.stack_len() == 0 && matches!(p.kind, DecisionKind::Priority) {
            break;
        }
        match p.kind {
            DecisionKind::ChooseNumber { reason: Reason::ChooseX, .. } => {
                asked = Some(());
                d.answer(Response::Number(3));
            }
            DecisionKind::ManaAbilities | DecisionKind::Pay { .. } => d.pay(vec![]),
            DecisionKind::Priority => d.answer(Response::Pass),
            _ => {
                let l = legal(&d);
                d.answer(l[0].clone());
            }
        }
    }
    assert!(asked.is_some(), "X announced");
    assert_eq!(d.game.life(P0), 23, "X = 3");
}

/// Station: tap another creature you control (sorcery timing) to put charge counters equal to
/// its power on this; at 8+ the Spacecraft is an artifact creature with base P/T 5/4 and its
/// station abilities, and before that it has no P/T.
/// CR: 702.184a, 722.2a, 722.2b, 722.2c
#[test]
fn station() {
    let src = r#"(card "Hauler" (cost {0}) (types creature) (pt 6 6))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Atmospheric Greenhouse", "Grizzly Bears", "Hauler"], ..Spec::default() },
        Spec::default(),
    );
    let ship = named(&d, "Atmospheric Greenhouse").unwrap();
    let charge = |d: &Driver| {
        d.game
            .view(Audience::Omniscient)
            .battlefield
            .iter()
            .find(|o| o.id == ship)
            .unwrap()
            .counters
            .iter()
            .filter(|c| c.0 == "charge")
            .map(|c| c.1)
            .sum::<u32>()
    };
    let station_with = |d: &mut Driver, name: &str| {
        let tapper = named(d, name).unwrap();
        let act = legal(d)
            .into_iter()
            .find(|r| matches!(r, Response::Activate { source, .. } if *source == ship))
            .expect("station");
        d.answer(act);
        for _ in 0..20 {
            let Some(p) = d.game.pending() else { break };
            match p.kind {
                DecisionKind::ChooseObject { .. } => d.answer(Response::Object(tapper)),
                DecisionKind::Pay { .. } => {
                    let l = legal(d);
                    d.answer(
                        l.iter().find(|r| matches!(r, Response::PayPart(_))).cloned().unwrap_or_else(|| l[0].clone()),
                    );
                }
                _ => break,
            }
        }
        d.pass_until(|g| g.stack_len() == 0 && g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Priority)));
    };
    assert_eq!(d.game.chars(ship).unwrap().power, None, "no P/T below 8 (722.2c)");
    station_with(&mut d, "Grizzly Bears");
    assert_eq!(charge(&d), 2, "the Bears' power");
    assert!(!d.game.chars(ship).unwrap().is(tcg_ir::CardType::Creature));
    station_with(&mut d, "Hauler");
    assert_eq!(charge(&d), 8);
    let c = d.game.chars(ship).unwrap();
    assert!(c.is(tcg_ir::CardType::Creature) && c.is(tcg_ir::CardType::Artifact));
    assert_eq!((c.power, c.toughness), (Some(5), Some(4)));
    assert!(c.has("flying") && c.has("trample"));
}

/// Damage from several sources at once, prevented by one effect: the additional effect happens
/// once for all of it (Phantom Wurm ruling: "only one +1/+1 counter is removed").
/// CR: 615.5, 615.13
#[test]
fn simultaneous_damage_prevented_once() {
    let src = r#"(card "Phantom" (cost {0}) (types creature) (subtypes spirit) (pt 2 0)
        (static (replace (enters _ (is this)) (modify (with-counters +1/+1 4))))
        (static (prevent (dealt-damage :to-object (_ (is this))) :then (remove-counters this +1/+1 1))))
      (card "Crossfire" (cost {0}) (types instant)
        (spell (target t (permanents (subtype spirit))) (together (for-each c (permanents (subtype bear)) (damage c 2 t)))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Grizzly Bears", "Runeclaw Bear"],
            hand: vec!["Phantom", "Crossfire"],
            ..Spec::default()
        },
        Spec::default(),
    );
    d.cast(P0, "Phantom", &[], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let wurm = named(&d, "Phantom").unwrap();
    d.cast(P0, "Crossfire", &[TargetChoice::Object(wurm)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let v = d.game.view(Audience::Omniscient);
    assert_eq!(v.battlefield.iter().find(|o| o.id == wurm).unwrap().damage, 0, "all prevented");
    assert_eq!(d.game.chars(wurm).unwrap().toughness, Some(3), "one counter removed");
}

/// Monstrosity: the counters and the designation once only; "becomes monstrous" triggers, and
/// X is read by the creature's other abilities. A copy isn't monstrous (not copiable).
/// CR: 701.37a, 701.37b, 701.37c
#[test]
fn monstrosity() {
    let src = r#"(card "Hydra" (cost {0}) (types creature) (pt 1 1)
        (activated (cost {X}{G}) (monstrosity x))
        (triggered (performs _ (is this) :action monstrosity) (gain-life you (designation-value this monstrous)))
        (static :if (holds this (designated monstrous)) (affect this (add-ability (keyword trample)))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: [vec!["Forest"; 8], vec!["Hydra"]].concat(), ..Spec::default() },
        Spec::default(),
    );
    let hydra = named(&d, "Hydra").unwrap();
    let activate = |d: &mut Driver, x: u32| {
        let act = legal(d)
            .into_iter()
            .find(|r| matches!(r, Response::Activate { source, .. } if *source == hydra))
            .expect("monstrosity");
        d.answer(act);
        for _ in 0..40 {
            let Some(p) = d.game.pending() else { break };
            match p.kind {
                DecisionKind::ChooseNumber { reason: Reason::ChooseX, .. } => d.answer(Response::Number(x)),
                DecisionKind::ManaAbilities | DecisionKind::Pay { .. } => d.pay(vec![]),
                _ => break,
            }
        }
        d.pass_until(|g| g.stack_len() == 0);
    };
    activate(&mut d, 3);
    let c = d.game.chars(hydra).unwrap();
    assert_eq!(c.power, Some(4));
    assert!(c.has("trample"));
    assert_eq!(d.game.life(P0), 23, "X = 3 as it became monstrous");
    activate(&mut d, 2);
    assert_eq!(d.game.chars(hydra).unwrap().power, Some(4), "already monstrous");
    assert_eq!(d.game.life(P0), 23);
}

/// Adapt does nothing with a +1/+1 counter already there.
/// CR: 701.46a
#[test]
fn adapt() {
    let src = r#"(card "Newt" (cost {0}) (types creature) (pt 1 1) (activated (cost {0}) (adapt 2)))"#;
    let mut d =
        tcg_harness::scenario_with(cards(src), Spec { battlefield: vec!["Newt"], ..Spec::default() }, Spec::default());
    let newt = named(&d, "Newt").unwrap();
    for _ in 0..2 {
        let act = legal(&d)
            .into_iter()
            .find(|r| matches!(r, Response::Activate { source, .. } if *source == newt))
            .expect("adapt");
        d.answer(act);
        d.pass_until(|g| g.stack_len() == 0 && g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Priority)));
        assert_eq!(d.game.chars(newt).unwrap().power, Some(3));
    }
}

/// Toxic: combat damage to a player also gives poison counters equal to the total toxic value,
/// several toxic abilities added up, beside the life loss; noncombat damage doesn't.
/// CR: 702.164a, 702.164b, 702.164c, 120.3g
#[test]
fn toxic_adds_up() {
    let src = r#"(card "Viper" (cost {0}) (types creature) (pt 2 2) (keyword toxic 2)
        (activated (cost {0}) (target t (players)) (damage this 1 t)))
      (card "Nurse" (cost {0}) (types enchantment)
        (static (affect (permanents (and creature (controlled-by you))) (add-ability (keyword toxic 1)))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Viper", "Nurse", "Nurse"], ..Spec::default() },
        Spec::default(),
    );
    let poison = |d: &Driver| {
        d.game.view(Audience::Omniscient).players[1]
            .counters
            .iter()
            .filter(|c| c.0 == "poison")
            .map(|c| c.1)
            .sum::<u32>()
    };
    let viper = named(&d, "Viper").unwrap();
    let act = legal(&d)
        .into_iter()
        .find(|r| matches!(r, Response::Activate { source, .. } if *source == viper))
        .expect("ping");
    d.answer(act);
    d.answer(Response::Target(TargetChoice::Player(P1)));
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!((d.game.life(P1), poison(&d)), (19, 0), "noncombat damage");
    d.pass_until(|g| g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Declare(DeclareKind::Attackers))));
    d.answer(Response::Attack { attacker: viper, defender: P1 });
    d.pass_until(|g| g.step() == Some(Step::EndOfCombat));
    assert_eq!((d.game.life(P1), poison(&d)), (17, 4), "2 + 1 + 1");
}

/// Nothing on the stack and a player has priority (no choice of a resolution is pending).
fn settled(g: &Game) -> bool {
    g.stack_len() == 0 && g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Priority))
}

/// The Ring tempts you: the emblem, its Ring-bearer (legendary; can't be blocked by creatures with
/// greater power), its level from the number of temptations; with no creature it still tempts.
/// CR: 701.54a, 701.54c, 701.54d, 701.54e
#[test]
fn the_ring_tempts_you() {
    let src = r#"(card "Temptation" (cost {0}) (types instant) (spell (the-ring-tempts-you)))
      (card "Counter" (cost {0}) (types enchantment)
        (triggered (acts you :action the-ring-tempts) (gain-life you 1))
        (triggered (performs _ (controlled-by you) :action the-ring-tempts) (gain-life you 10)))
      (card "Hobbit" (cost {0}) (types creature) (pt 2 2))
      (card "Wall" (cost {0}) (types creature) (pt 2 9))
      (card "Ogre" (cost {0}) (types creature) (pt 3 3))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Counter", "Hobbit"], hand: vec!["Temptation"; 4], ..Spec::default() },
        Spec { battlefield: vec!["Ogre", "Wall"], ..Spec::default() },
    );
    for i in 1..=4 {
        d.cast(P0, "Temptation", &[], vec![]);
        d.pass_until(settled);
        assert_eq!(d.game.life(P0), 20 + 11 * i, "the same creature counts as chosen each time");
    }
    let hobbit = named(&d, "Hobbit").unwrap();
    assert!(d.game.chars(hobbit).unwrap().supertypes.contains(&tcg_ir::Supertype::Legendary));
    d.pass_until(|g| g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Declare(DeclareKind::Attackers))));
    let before = d.game.view(Audience::Omniscient);
    let (hand, grave) = (before.players[0].hand.len(), before.players[0].graveyard.len());
    d.answer(Response::Attack { attacker: hobbit, defender: P1 });
    // The Ring's second ability: the discard.
    d.pass_until(|g| g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::ChooseObject { .. })));
    d.answer(legal(&d)[0].clone());
    d.pass_until(|g| g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Declare(DeclareKind::Blockers))));
    let v = d.game.view(Audience::Omniscient);
    assert_eq!(v.players[0].hand.len(), hand, "drew, then discarded");
    assert_eq!(d.game.turn_number(), 1, "still the first turn");
    assert_eq!(v.players[0].graveyard.len(), grave + 1, "one discard");
    let (ogre, wall) = (named(&d, "Ogre").unwrap(), named(&d, "Wall").unwrap());
    assert!(!legal(&d).iter().any(|r| matches!(r, Response::Block { blocker, .. } if *blocker == ogre)), "power 3");
    d.answer(Response::Block { blocker: wall, attacker: hobbit });
    d.pass_until(|g| g.step() == Some(Step::PostcombatMain));
    assert!(named(&d, "Wall").is_none(), "sacrificed at end of combat (it survives the damage)");
}

/// The fourth temptation's ability: combat damage to a player, each opponent loses 3. With no
/// creature, the Ring still tempts you and nothing is chosen.
/// CR: 701.54c, 701.54d
#[test]
fn the_ring_fourth_ability_and_no_creature() {
    let src = r#"(card "Temptation" (cost {0}) (types instant) (spell (the-ring-tempts-you)))
      (card "Counter" (cost {0}) (types enchantment)
        (triggered (acts you :action the-ring-tempts) (gain-life you 1))
        (triggered (performs _ (controlled-by you) :action the-ring-tempts) (gain-life you 10)))
      (card "Hobbit" (cost {0}) (types creature) (pt 2 2) (keyword haste))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Counter"],
            hand: [vec!["Temptation"; 4], vec!["Hobbit"]].concat(),
            ..Spec::default()
        },
        Spec::default(),
    );
    for i in 1..=4 {
        if i == 4 {
            d.cast(P0, "Hobbit", &[], vec![]);
            d.pass_until(settled);
        }
        d.cast(P0, "Temptation", &[], vec![]);
        d.pass_until(settled);
    }
    assert_eq!(d.game.life(P0), 20 + 4 + 10, "a creature was chosen only the fourth time");
    let hobbit = named(&d, "Hobbit").unwrap();
    d.pass_until(|g| g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Declare(DeclareKind::Attackers))));
    d.answer(Response::Attack { attacker: hobbit, defender: P1 });
    d.pass_until(|g| g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::ChooseObject { .. })));
    d.answer(legal(&d)[0].clone());
    d.pass_until(|g| g.step() == Some(Step::PostcombatMain));
    assert_eq!(d.game.life(P1), 20 - 2 - 3);
}

/// A Ring-bearer stops being one when another player gains control of it, for good.
/// CR: 701.54a
#[test]
fn a_ring_bearer_under_another_players_control() {
    let src = r#"(card "Temptation" (cost {0}) (types instant) (spell (the-ring-tempts-you)))
      (card "Lend" (cost {0}) (types instant)
        (spell (target t (permanents creature)) (target q (opponents)) (effect :end-of-turn (affect t (control q)))))
      (card "Hobbit" (cost {0}) (types creature) (pt 2 2))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Hobbit"], hand: vec!["Temptation", "Lend"], ..Spec::default() },
        Spec::default(),
    );
    let hobbit = named(&d, "Hobbit").unwrap();
    let legendary = |d: &Driver| d.game.chars(hobbit).unwrap().supertypes.contains(&tcg_ir::Supertype::Legendary);
    d.cast(P0, "Temptation", &[], vec![]);
    d.pass_until(settled);
    assert!(legendary(&d));
    d.cast(P0, "Lend", &[TargetChoice::Object(hobbit), TargetChoice::Player(P1)], vec![]);
    d.pass_until(settled);
    assert!(!legendary(&d));
    let turn = d.game.turn_number();
    d.pass_until(|g| g.turn_number() > turn);
    assert_eq!(d.game.chars(hobbit).unwrap().controller, P0, "back");
    assert!(!legendary(&d));
}

/// X of "monstrosity X" is read as the permanent last existed, if it left before its "becomes
/// monstrous" ability resolved (Hydra Broodmaster ruling).
/// CR: 701.37c, 608.2h
#[test]
fn monstrosity_x_after_it_left() {
    let src = r#"(card "Brood" (cost {0}) (types creature) (pt 1 1)
        (activated (cost {0}) (monstrosity 3))
        (triggered (performs _ (is this) :action monstrosity) (gain-life you (designation-value this monstrous)))
        (activated (cost (sacrifice _ (permanents (is this)))) (gain-life you 1)))"#;
    let mut d =
        tcg_harness::scenario_with(cards(src), Spec { battlefield: vec!["Brood"], ..Spec::default() }, Spec::default());
    let acts = |d: &Driver| legal(d).into_iter().filter(|r| matches!(r, Response::Activate { .. })).collect::<Vec<_>>();
    let monstrous = acts(&d)[0].clone();
    d.answer(monstrous);
    // Until the trigger is on the stack.
    d.pass_until(|g| {
        g.stack_len() == 1
            && g.battlefield().iter().any(|&o| g.chars(o).is_some_and(|c| c.name == "Brood" && c.power == Some(4)))
            && g.pending().is_some_and(|p| p.decider == P0 && matches!(p.kind, DecisionKind::Priority))
    });
    let sac = acts(&d)[1].clone();
    d.answer(sac);
    for _ in 0..6 {
        match d.game.pending().map(|p| p.kind.clone()) {
            Some(DecisionKind::ChooseObject { .. } | DecisionKind::Pay { .. }) => {
                let l = legal(&d);
                d.answer(l[0].clone());
            }
            _ => break,
        }
    }
    d.pass_until(settled);
    assert!(named(&d, "Brood").is_none());
    assert_eq!(d.game.life(P0), 20 + 1 + 3);
}

/// "Up to one target": with a target chosen that is illegal on resolution, nothing happens (Rangers
/// of Ithilien ruling); with no target chosen, the rest does.
/// CR: 608.2b
#[test]
fn up_to_targets_all_illegal() {
    let src = r#"(card "Coax" (cost {0}) (types instant)
        (spell (target t (permanents creature) :up-to 1) (tap t) (gain-life you 5)))
      (card "Newt" (cost {0}) (types creature) (pt 1 1))
      (card "Test Zap" (cost {0}) (types instant) (spell (target t (permanents creature)) (destroy t)))"#;
    for choose in [true, false] {
        let mut d = tcg_harness::scenario_with(
            cards(src),
            Spec { battlefield: vec!["Newt"], hand: vec!["Coax", "Test Zap"], ..Spec::default() },
            Spec::default(),
        );
        let newt = named(&d, "Newt").unwrap();
        let coax = d.find(P0, "Coax", false);
        d.answer(Response::Cast(coax));
        for _ in 0..10 {
            let l = legal(&d);
            let target = Response::Target(TargetChoice::Object(newt));
            if choose && l.contains(&target) {
                d.answer(target);
            } else if let Some(r) = l.iter().find(|r| matches!(r, Response::Done)) {
                d.answer(r.clone());
            } else {
                break;
            }
            if d.game.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Priority)) {
                break;
            }
        }
        d.pay(vec![]);
        assert_eq!(d.game.stack_len(), 1, "Coax is cast");
        d.cast(P0, "Test Zap", &[TargetChoice::Object(newt)], vec![]);
        d.pass_until(settled);
        assert_eq!(d.game.life(P0), if choose { 20 } else { 25 });
    }
}

const BESTOWER: &str = r#"(card "Eidolon" (cost {1}) (types enchantment creature) (subtypes spirit) (pt 1 1)
        (bestow (cost {2}))
        (keyword lifelink)
        (static (affect (enchanted) (modify-pt 2 2) (add-ability (keyword lifelink)))))
      (card "Bear" (cost {0}) (types creature) (subtypes bear) (pt 2 2))
      (card "Test Zap" (cost {0}) (types instant) (spell (target t (permanents creature)) (destroy t)))
      (card "Imitate" (cost {0}) (types instant)
        (spell (target t (permanents enchantment)) (create-token-copy t)))"#;

/// Cast a card bestowed on `on`, up to the spell on the stack.
fn bestow(d: &mut Driver, card: &str, on: ObjectId) {
    let o = d.find(P0, card, false);
    d.answer(Response::Cast(o));
    for _ in 0..20 {
        match d.pending() {
            DecisionKind::ChooseNumber { reason: Reason::CastingCost, .. } => {
                let Some(DecisionContext::Cast { faces, .. }) = d.game.decision_context() else { panic!() };
                let i = faces.iter().position(|f| *f == CastFace::Bestow).expect("bestow");
                d.answer(Response::Number(i as u32));
            }
            DecisionKind::ChooseTarget { .. } => d.answer(Response::Target(TargetChoice::Object(on))),
            DecisionKind::ManaAbilities | DecisionKind::Pay { .. } => d.pay(vec![]),
            _ => break,
        }
    }
}

/// Bestow: an Aura on the stack and the battlefield, not a creature; unattached (its creature
/// dies) it stays as a creature; a copy of it isn't bestowed.
/// CR: 702.103a, 702.103b, 702.103f, 707.2
#[test]
fn bestowed_aura() {
    let mut d = tcg_harness::scenario_with(
        cards(BESTOWER),
        Spec {
            battlefield: vec!["Plains", "Plains", "Plains", "Bear"],
            hand: vec!["Eidolon", "Test Zap", "Imitate"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let bear = named(&d, "Bear").unwrap();
    bestow(&mut d, "Eidolon", bear);
    let spell = d.game.view(Audience::Omniscient).stack.last().unwrap().id;
    let c = d.game.chars(spell).unwrap();
    assert!(!c.is(tcg_ir::CardType::Creature) && c.subtypes == ["aura"], "{c:?}");
    d.pass_until(settled);
    let e = named(&d, "Eidolon").unwrap();
    assert!(!d.game.chars(e).unwrap().is(tcg_ir::CardType::Creature));
    let b = d.game.chars(bear).unwrap();
    assert!(b.power == Some(4) && b.has("lifelink"));
    d.cast(P0, "Imitate", &[TargetChoice::Object(e)], vec![]);
    d.pass_until(settled);
    let copies: Vec<_> = d.game.battlefield().iter().copied().filter(|&o| o != e).collect();
    let copy = copies.into_iter().find(|&o| d.game.chars(o).unwrap().name == "Eidolon").expect("the token");
    assert!(d.game.chars(copy).unwrap().is(tcg_ir::CardType::Creature), "not bestowed (707.2)");
    d.cast(P0, "Test Zap", &[TargetChoice::Object(bear)], vec![]);
    d.pass_until(settled);
    assert!(named(&d, "Bear").is_none());
    let c = d.game.chars(e).expect("still there");
    assert!(c.is(tcg_ir::CardType::Creature) && c.subtypes == ["spirit"] && c.power == Some(1));
}

/// With its target illegal as it resolves, a bestowed spell resolves as a creature spell. With
/// nothing to enchant it can still be cast as a creature.
/// CR: 702.103e, 608.3b
#[test]
fn bestow_with_an_illegal_target() {
    let mut d = tcg_harness::scenario_with(
        cards(BESTOWER),
        Spec { battlefield: vec!["Plains", "Plains", "Bear"], hand: vec!["Eidolon", "Test Zap"], ..Spec::default() },
        Spec::default(),
    );
    let bear = named(&d, "Bear").unwrap();
    bestow(&mut d, "Eidolon", bear);
    d.cast(P0, "Test Zap", &[TargetChoice::Object(bear)], vec![]);
    d.pass_until(settled);
    let e = named(&d, "Eidolon").expect("it resolved");
    let c = d.game.chars(e).unwrap();
    assert!(c.is(tcg_ir::CardType::Creature) && c.power == Some(1));
}

/// A rule an effect makes with a choice or a target in it keeps them: protection from the color
/// chosen (damage, blocking, Auras), "can't be blocked by target creature".
/// CR: 702.16c, 702.16e, 702.16f, 509.1b, 611.2d
#[test]
fn rules_with_bindings() {
    let src = r#"(card "Ward" (cost {0}) (types instant)
        (spell (target t (permanents creature)) (choose-color c :by you)
          (effect :end-of-turn (affect t (protection (color-is c))))))
      (card "Sneak" (cost {0}) (types instant)
        (spell (target t (permanents creature)) (target u (permanents creature) :other-than t)
          (effect :end-of-turn (affect t (block-restriction (not (is u)))))))
      (card "Blast" (cost {0}) (types instant) (colors white)
        (spell (for-each c (permanents (subtype bear)) (damage this 1 c))))
      (card "Cub" (cost {0}) (types creature) (subtypes bear) (pt 2 2))
      (card "Guard" (cost {0}) (types creature) (colors white) (pt 2 2))"#;
    // Protection from the chosen color (white is the first): damage.
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Cub"], hand: vec!["Ward", "Blast"], ..Spec::default() },
        Spec::default(),
    );
    let cub = named(&d, "Cub").unwrap();
    d.cast(P0, "Ward", &[TargetChoice::Object(cub)], vec![]);
    d.pass_until(|g| g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::ChooseNumber { .. })));
    d.answer(Response::Number(0));
    d.pass_until(settled);
    d.cast(P0, "Blast", &[], vec![]);
    d.pass_until(settled);
    let v = d.game.view(Audience::Omniscient);
    assert_eq!(v.battlefield.iter().find(|o| o.id == cub).unwrap().damage, 0, "white damage prevented");
    // Blocking, by a chosen color and by a target.
    for spell in ["Ward", "Sneak"] {
        let mut d = tcg_harness::scenario_with(
            cards(src),
            Spec { battlefield: vec!["Cub"], hand: vec![spell], ..Spec::default() },
            Spec { battlefield: vec!["Guard", "Grizzly Bears"], ..Spec::default() },
        );
        let (cub, guard) = (named(&d, "Cub").unwrap(), named(&d, "Guard").unwrap());
        let targets = [TargetChoice::Object(cub), TargetChoice::Object(guard)];
        d.cast(P0, spell, if spell == "Ward" { &targets[..1] } else { &targets[..] }, vec![]);
        if spell == "Ward" {
            d.pass_until(|g| g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::ChooseNumber { .. })));
            d.answer(Response::Number(0));
        }
        d.pass_until(settled);
        d.pass_until(|g| g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Declare(DeclareKind::Attackers))));
        d.answer(Response::Attack { attacker: cub, defender: P1 });
        d.pass_until(|g| g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Declare(DeclareKind::Blockers))));
        let blockers: Vec<_> = legal(&d)
            .into_iter()
            .filter_map(|r| if let Response::Block { blocker, .. } = r { Some(blocker) } else { None })
            .collect();
        assert_eq!(blockers, [named(&d, "Grizzly Bears").unwrap()], "{spell}");
    }
}

const AURAS: &str = r#"(card "Bear" (cost {0}) (types creature) (subtypes bear) (pt 2 2))
      (card "Bond" (cost {0}) (types enchantment) (subtypes aura) (enchant creature)
        (static (affect (enchanted) (modify-pt 1 1))))
      (card "Dominate" (cost {0}) (types enchantment) (subtypes aura) (enchant creature)
        (static (affect (enchanted) (control you))))
      (card "Echo Spell" (cost {0}) (types instant) (spell (target s (spells any)) (copy-spell s)))
      (card "Pilfer" (cost {0}) (types instant)
        (spell (target t (permanents enchantment)) (effect :forever (affect t (control you)))))
      (card "Fade" (cost {0}) (types instant) (spell (target t (permanents creature)) (phase-out t)))
      (card "Witness" (cost {0}) (types creature) (pt 5 5)
        (triggered (enters _ (and enchantment (attached-to (permanents (subtype bear))))) (gain-life you 1)))"#;

/// A copy of an Aura spell has the original's target: the token enchants it.
/// CR: 707.10, 707.10f, 608.3c
#[test]
fn copy_of_an_aura_spell_enchants_its_target() {
    let mut d = tcg_harness::scenario_with(
        cards(AURAS),
        Spec { battlefield: vec!["Bear"], hand: vec!["Bond", "Echo Spell"], ..Spec::default() },
        Spec::default(),
    );
    let bear = named(&d, "Bear").unwrap();
    d.cast(P0, "Bond", &[TargetChoice::Object(bear)], vec![]);
    let bond = d.game.stack_top().unwrap();
    d.cast(P0, "Echo Spell", &[TargetChoice::Object(bond)], vec![]);
    d.pass_until(settled);
    let v = d.game.view(Audience::Omniscient);
    assert_eq!(v.battlefield.iter().filter(|o| o.attached == Some(bear)).count(), 2, "the Aura and its copy");
    assert_eq!(d.game.chars(bear).unwrap().power, Some(4));
}

/// An Aura phases out with the creature it enchants, whoever controls it, and phases in only with
/// it: the Aura's controller's untap step doesn't bring it back.
/// CR: 702.26g
#[test]
fn an_aura_phases_out_with_what_it_enchants() {
    let mut d = tcg_harness::scenario_with(
        cards(AURAS),
        Spec { hand: vec!["Bond", "Fade"], ..Spec::default() },
        Spec { battlefield: vec!["Bear"], ..Spec::default() },
    );
    let bear = named(&d, "Bear").unwrap();
    d.cast(P0, "Bond", &[TargetChoice::Object(bear)], vec![]);
    d.pass_until(settled);
    let bond = named(&d, "Bond").unwrap();
    d.cast(P0, "Fade", &[TargetChoice::Object(bear)], vec![]);
    d.pass_until(settled);
    assert!(!d.game.battlefield().contains(&bear) && !d.game.battlefield().contains(&bond), "both phased out");
    d.pass_until(|g| g.turn_number() == 2 && g.step() == Some(Step::PrecombatMain));
    assert!(d.game.battlefield().contains(&bear) && d.game.battlefield().contains(&bond), "in together");
    assert_eq!(d.game.chars(bear).unwrap().power, Some(3));
    // The creature's controller is the other player now: the Aura waits for the creature.
    let mut d = tcg_harness::scenario_with(
        cards(AURAS),
        Spec { battlefield: vec!["Bear"], ..Spec::default() },
        Spec { hand: vec!["Bond", "Fade"], ..Spec::default() },
    );
    d.pass_until(|g| g.turn_number() == 2 && g.step() == Some(Step::PrecombatMain));
    let bear = named(&d, "Bear").unwrap();
    d.cast(P1, "Bond", &[TargetChoice::Object(bear)], vec![]);
    d.pass_until(settled);
    let bond = named(&d, "Bond").unwrap();
    d.pass_until(|g| g.turn_number() == 2 && g.step() == Some(Step::PostcombatMain));
    d.cast(P1, "Fade", &[TargetChoice::Object(bear)], vec![]);
    d.pass_until(settled);
    assert!(!d.game.battlefield().contains(&bond));
    d.pass_until(|g| g.turn_number() == 3 && g.step() == Some(Step::PrecombatMain));
    assert!(d.game.battlefield().contains(&bear) && d.game.battlefield().contains(&bond));
}

/// "You control enchanted creature" depends on an effect that changes the control of its Aura: the
/// player who took the Aura controls the creature.
/// CR: 613.8a, 613.8b, 109.5
#[test]
fn a_stolen_control_aura_gives_the_thief_the_creature() {
    let mut d = tcg_harness::scenario_with(
        cards(AURAS),
        Spec { hand: vec!["Dominate"], ..Spec::default() },
        Spec { battlefield: vec!["Bear"], hand: vec!["Pilfer"], ..Spec::default() },
    );
    let bear = named(&d, "Bear").unwrap();
    d.cast(P0, "Dominate", &[TargetChoice::Object(bear)], vec![]);
    d.pass_until(settled);
    assert_eq!(d.game.chars(bear).unwrap().controller, P0);
    let aura = named(&d, "Dominate").unwrap();
    d.pass_until(|g| g.turn_number() == 2 && g.step() == Some(Step::PrecombatMain));
    d.cast(P1, "Pilfer", &[TargetChoice::Object(aura)], vec![]);
    d.pass_until(settled);
    assert_eq!(d.game.chars(aura).unwrap().controller, P1);
    assert_eq!(d.game.chars(bear).unwrap().controller, P1);
}

/// A resolving Aura enters attached: an enters trigger sees what it enchants.
/// CR: 608.3c, 603.6a
#[test]
fn a_resolving_aura_enters_attached() {
    let mut d = tcg_harness::scenario_with(
        cards(AURAS),
        Spec { battlefield: vec!["Bear", "Witness"], hand: vec!["Bond"], ..Spec::default() },
        Spec::default(),
    );
    let bear = named(&d, "Bear").unwrap();
    d.cast(P0, "Bond", &[TargetChoice::Object(bear)], vec![]);
    d.pass_until(settled);
    assert_eq!(d.game.life(P0), 21);
}

/// Mentor targets an attacking creature with less power than its own, judged again on resolution.
/// CR: 702.134a, 608.2b
#[test]
fn mentor() {
    let src = r#"(card "Coach" (cost {0}) (types creature) (pt 3 3) (keyword mentor))
      (card "Cub" (cost {0}) (types creature) (pt 2 2))
      (card "Peer" (cost {0}) (types creature) (pt 3 3))
      (card "Idle" (cost {0}) (types creature) (pt 1 1))
      (card "Swell" (cost {0}) (types instant)
        (spell (target t (permanents creature)) (effect :end-of-turn (affect t (modify-pt 3 3)))))"#;
    for swell in [false, true] {
        let mut d = tcg_harness::scenario_with(
            cards(src),
            Spec { battlefield: vec!["Coach", "Cub", "Peer", "Idle"], hand: vec!["Swell"], ..Spec::default() },
            Spec::default(),
        );
        let [coach, cub, peer] = ["Coach", "Cub", "Peer"].map(|n| named(&d, n).unwrap());
        d.pass_until(|g| g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Declare(DeclareKind::Attackers))));
        for attacker in [coach, cub, peer] {
            d.answer(Response::Attack { attacker, defender: P1 });
        }
        d.pass_until(|g| {
            g.stack_len() > 0 || g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::ChooseTarget { .. }))
        });
        if let DecisionKind::ChooseTarget { among, .. } = d.pending() {
            assert_eq!(among, &[TargetChoice::Object(cub)], "an attacker with less power only");
            d.answer(Response::Target(TargetChoice::Object(cub)));
        }
        d.pass_until(|g| g.stack_len() > 0);
        if swell {
            d.cast(P0, "Swell", &[TargetChoice::Object(cub)], vec![]);
        }
        d.pass_until(settled);
        assert_eq!(d.game.chars(cub).unwrap().power, Some(if swell { 5 } else { 3 }));
    }
}

/// Afterlife N makes N Spirits as its permanent dies; two instances trigger separately.
/// CR: 702.135a, 702.135b
#[test]
fn afterlife() {
    let src = r#"(card "Ghostly" (cost {0}) (types creature) (pt 1 1) (keyword afterlife 2) (keyword afterlife 1))
      (card "Test Zap" (cost {0}) (types instant) (spell (target t (permanents creature)) (destroy t)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Ghostly"], hand: vec!["Test Zap"], ..Spec::default() },
        Spec::default(),
    );
    let g = named(&d, "Ghostly").unwrap();
    d.cast(P0, "Test Zap", &[TargetChoice::Object(g)], vec![]);
    d.pass_until(settled);
    let spirits: Vec<_> = d
        .game
        .battlefield()
        .iter()
        .filter_map(|&o| d.game.chars(o))
        .filter(|c| c.name == "Spirit" && c.power == Some(1) && c.is(tcg_ir::CardType::Creature))
        .collect();
    assert_eq!(spirits.len(), 3);
}

/// Mentor's source gone before it resolves: its power as it last existed is compared (Aurelia ruling).
/// "Whenever one or more counters are put on this creature for the first time each turn" triggers
/// once for two kinds put on it at once, and not for later ones (Danny Pink).
/// CR: 702.134a, 608.2h, 603.2c
#[test]
fn mentor_after_it_left_and_first_counters_each_turn() {
    let src = r#"(card "Coach" (cost {0}) (types creature) (subtypes coach) (pt 3 3) (keyword mentor))
      (card "Cub" (cost {0}) (types creature) (pt 2 2)
        (triggered (one-or-more (counters-put _ (is this))) :nth 1 (gain-life you 1)))
      (card "Test Zap" (cost {0}) (types instant) (spell (target t (permanents creature)) (destroy t)))
      (card "Both" (cost {0}) (types instant)
        (spell (target t (permanents creature))
          (together (put-counters t +1/+1 1) (put-counters t charge 1))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Coach", "Cub"], hand: vec!["Test Zap", "Both", "Both"], ..Spec::default() },
        Spec::default(),
    );
    let [coach, cub] = ["Coach", "Cub"].map(|n| named(&d, n).unwrap());
    d.pass_until(|g| g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Declare(DeclareKind::Attackers))));
    for attacker in [coach, cub] {
        d.answer(Response::Attack { attacker, defender: P1 });
    }
    d.pass_until(|g| g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::ChooseTarget { .. })));
    d.answer(Response::Target(TargetChoice::Object(cub)));
    d.pass_until(|g| g.stack_len() > 0);
    d.cast(P0, "Test Zap", &[TargetChoice::Object(coach)], vec![]);
    d.pass_until(settled);
    assert_eq!(d.game.chars(cub).unwrap().power, Some(3), "3 > 2 as it last existed");
    assert_eq!(d.game.life(P0), 21);
    d.cast(P0, "Both", &[TargetChoice::Object(cub)], vec![]);
    d.pass_until(settled);
    assert_eq!(d.game.life(P0), 21, "not the first time");
    // The first time, two kinds at once: one trigger.
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Cub"], hand: vec!["Both", "Both"], ..Spec::default() },
        Spec::default(),
    );
    let cub = named(&d, "Cub").unwrap();
    for _ in 0..2 {
        d.cast(P0, "Both", &[TargetChoice::Object(cub)], vec![]);
        d.pass_until(settled);
        assert_eq!(d.game.life(P0), 21);
    }
}

/// Rules on players and objects keep the bindings of the effect that made them: "can't cast spells
/// with the same name as that creature" (Reflector Mage; also once the turn it was made in is over),
/// "as though they had flash" and "can't be countered by" for a chosen color.
/// CR: 611.2d, 101.2, 601.3b, 608.2h
#[test]
fn rules_on_players_with_bindings() {
    let src = r#"(card "Reflect" (cost {0}) (types instant)
        (spell (target t (permanents creature)) (let o (owner-of t)) (move t :to hand)
          (effect :until-your-next-turn (affect o (cant-cast (same-name-as t))))))
      (card "Haste Maker" (cost {0}) (types instant)
        (spell (choose-color c :by you) (effect :end-of-turn (affect you (flash-for (color-is c))))))
      (card "White Cat" (cost {0}) (types creature) (colors white) (pt 1 1))
      (card "Red Cat" (cost {0}) (types creature) (colors red) (pt 1 1))
      (card "Blank" (cost {0}) (types instant) (spell (gain-life you 0)))"#;
    let castable = |d: &Driver, p: PlayerId, n: &str| {
        let o = d.find(p, n, false);
        legal(d).contains(&Response::Cast(o))
    };
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { hand: vec!["Reflect"], ..Spec::default() },
        Spec { battlefield: vec!["Red Cat"], hand: vec!["White Cat"], ..Spec::default() },
    );
    let cat = named(&d, "Red Cat").unwrap();
    d.cast(P0, "Reflect", &[TargetChoice::Object(cat)], vec![]);
    d.pass_until(settled);
    d.pass_until(|g| {
        g.turn_number() == 2
            && g.step() == Some(Step::PrecombatMain)
            && g.pending().is_some_and(|p| p.decider == P1 && matches!(p.kind, DecisionKind::Priority))
    });
    assert!(castable(&d, P1, "White Cat"));
    assert!(!castable(&d, P1, "Red Cat"), "the same name as the creature returned");
    // Flash for a chosen color (white is the first), with a spell on the stack.
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { hand: vec!["Haste Maker", "White Cat", "Red Cat", "Blank"], ..Spec::default() },
        Spec::default(),
    );
    d.cast(P0, "Haste Maker", &[], vec![]);
    d.pass_until(|g| g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::ChooseNumber { .. })));
    d.answer(Response::Number(0));
    d.pass_until(settled);
    d.cast(P0, "Blank", &[], vec![]);
    assert!(castable(&d, P0, "White Cat"), "as though it had flash");
    assert!(!castable(&d, P0, "Red Cat"));
}

fn can_cast_now(d: &Driver, p: PlayerId, n: &str) -> bool {
    legal(d).contains(&Response::Cast(d.find(p, n, false)))
}

/// Mana spent as though it were of any color pays colored and hybrid symbols, not {C}; of any type
/// pays {C} too. It is limited to what the rule names, and the mana spent keeps its color.
/// CR: 609.4b, 107.4c, 107.4e
#[test]
fn spend_mana_as_though() {
    let src = r#"(card "Prism" (cost {0}) (types artifact) (static (affect you (spend-mana-as any-color (and spell creature)))))
      (card "Lattice" (cost {0}) (types artifact) (static (affect you (spend-mana-as any-type))))
      (card "Beast" (cost {R}{W/B}{1}) (types creature) (pt 3 3)
        (triggered (enters x (is this)) (gain-life you (mana-spent x green))))
      (card "Bolt" (cost {R}) (types instant) (spell (gain-life you 1)))
      (card "Void" (cost {C}) (types creature) (pt 1 1))
      (card "Engine" (cost {0}) (types artifact) (activated (cost {U}) (gain-life you 5)))"#;
    let hand = vec!["Beast", "Bolt", "Void"];
    for (helper, beast, bolt, void, engine) in [
        (None, false, false, false, false),
        (Some("Prism"), true, false, false, false),
        (Some("Lattice"), true, true, true, true),
    ] {
        let mut field = vec!["Forest", "Forest", "Forest", "Engine"];
        field.extend(helper);
        let mut d = tcg_harness::scenario_with(
            cards(src),
            Spec { battlefield: field, hand: hand.clone(), ..Spec::default() },
            Spec::default(),
        );
        let engine_now = |d: &Driver| {
            let e = named(d, "Engine").unwrap();
            legal(d).iter().any(|r| matches!(r, Response::Activate { source, .. } if *source == e))
        };
        assert_eq!(can_cast_now(&d, P0, "Beast"), beast, "{helper:?}");
        assert_eq!(can_cast_now(&d, P0, "Bolt"), bolt, "{helper:?}");
        assert_eq!(can_cast_now(&d, P0, "Void"), void, "{helper:?}");
        assert_eq!(engine_now(&d), engine, "{helper:?}");
        if beast {
            d.cast(P0, "Beast", &[], vec![]);
            d.pass_until(settled);
            assert!(named(&d, "Beast").is_some());
            assert_eq!(d.game.life(P0), 23, "three green mana were spent");
        }
    }
}

/// On a card: its effect's controller may, to cast that card from where it is.
/// CR: 609.4b, 601.2g
#[test]
fn spend_mana_as_though_for_a_card() {
    let src = r#"(card "Heist" (cost {0}) (types instant)
        (spell (target q (players)) (as e (move (top-of-library q 1) :to exile))
          (effect :end-of-turn (affect e (may-play) (spend-mana-as any-color)))))
      (card "Plain Heist" (cost {0}) (types instant)
        (spell (target q (players)) (as e (move (top-of-library q 1) :to exile)) (effect :end-of-turn (affect e (may-play)))))
      (card "Red Cat" (cost {R}{R}) (types creature) (pt 2 2))"#;
    for (spell, can) in [("Heist", true), ("Plain Heist", false)] {
        let mut d = tcg_harness::scenario_with(
            cards(src),
            Spec { battlefield: vec!["Forest", "Forest"], hand: vec![spell], ..Spec::default() },
            Spec { library: Some(vec!["Red Cat"; 30]), ..Spec::default() },
        );
        d.cast(P0, spell, &[TargetChoice::Player(P1)], vec![]);
        d.pass_until(settled);
        let cat = d
            .game
            .view(Audience::Omniscient)
            .exile
            .iter()
            .map(|o| o.id)
            .find(|&o| d.game.chars(o).is_some_and(|c| c.name == "Red Cat"));
        let cat = cat.expect("exiled");
        assert_eq!(legal(&d).contains(&Response::Cast(cat)), can, "{spell}");
        if can {
            d.answer(Response::Cast(cat));
            d.pay(vec![]);
            d.pass_until(settled);
            assert!(named(&d, "Red Cat").is_some());
        }
    }
}

/// "Costs {2} less to cast if it targets a tapped creature": castable with the reduced mana when
/// such a target exists, and priced by the target chosen.
/// CR: 601.2c, 601.2f
#[test]
fn reduction_by_target() {
    let src = r#"(card "Test Rebuke" (cost {2}{G}) (types instant)
        (static :zone stack (cost-reduction (and (is this) (targets (and creature tapped))) 2))
        (spell (target t (permanents creature)) (destroy t)))
      (card "Tapper" (cost {0}) (types instant) (spell (target t (permanents creature)) (tap t)))
      (card "Cub" (cost {0}) (types creature) (pt 1 1))
      (card "Elder" (cost {0}) (types creature) (pt 2 2))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Forest"], hand: vec!["Test Rebuke", "Tapper"], ..Spec::default() },
        Spec { battlefield: vec!["Cub", "Elder"], ..Spec::default() },
    );
    assert!(!can_cast_now(&d, P0, "Test Rebuke"), "no tapped creature");
    let cub = named(&d, "Cub").unwrap();
    d.cast(P0, "Tapper", &[TargetChoice::Object(cub)], vec![]);
    d.pass_until(settled);
    assert!(can_cast_now(&d, P0, "Test Rebuke"));
    d.cast(P0, "Test Rebuke", &[TargetChoice::Object(cub)], vec![]);
    d.pass_until(settled);
    assert!(named(&d, "Cub").is_none());
    // With mana for the full cost, an untapped target costs all of it.
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Forest", "Forest", "Forest"],
            hand: vec!["Test Rebuke", "Tapper"],
            ..Spec::default()
        },
        Spec { battlefield: vec!["Cub", "Elder"], ..Spec::default() },
    );
    let elder = named(&d, "Elder").unwrap();
    d.cast(P0, "Test Rebuke", &[TargetChoice::Object(elder)], vec![]);
    d.pass_until(settled);
    assert!(named(&d, "Elder").is_none());
    let v = d.game.view(Audience::Omniscient);
    assert_eq!(v.battlefield.iter().filter(|o| o.controller == P0 && o.tapped).count(), 3);
}

/// A reduction applies after everything is added: X, kicker, an optional additional cost. The X
/// offered counts it.
/// CR: 601.2f, 118.7a, 107.3
#[test]
fn reductions_apply_after_additions() {
    let src = r#"(card "Medallion" (cost {0}) (types artifact) (static (cost-reduction (and spell (controlled-by you)) 2)))
      (card "Test Blaze" (cost {X}{R}) (types instant) (spell (gain-life you x)))
      (card "Test Kick" (cost {R}) (types instant) (keyword kicker {2})
        (spell (gain-life you 1) (if (kicked) (gain-life you 2))))
      (card "Test Back" (cost {R}) (types instant) (keyword buyback (cost {2})) (spell (gain-life you 1)))"#;
    let tapped = |d: &Driver| {
        let v = d.game.view(Audience::Omniscient);
        v.battlefield.iter().filter(|o| o.controller == P0 && o.tapped).count()
    };
    for (card, lands, number, life, paid) in
        [("Test Blaze", 2, 3, 23, 2), ("Test Kick", 1, 1, 23, 1), ("Test Back", 1, 1, 21, 1)]
    {
        let mut field = vec!["Mountain"; lands];
        field.push("Medallion");
        let mut d = tcg_harness::scenario_with(
            cards(src),
            Spec { battlefield: field, hand: vec![card], ..Spec::default() },
            Spec::default(),
        );
        let o = d.find(P0, card, false);
        d.answer(Response::Cast(o));
        assert!(legal(&d).contains(&Response::Number(number)), "{card}: {:?}", legal(&d));
        d.answer(Response::Number(number));
        d.pay(vec![]);
        d.pass_until(settled);
        assert_eq!((d.game.life(P0), tapped(&d)), (life, paid), "{card}");
    }
}

/// "You may play that card" lets it be cast as any face it could be cast as: its Adventure, one
/// half of a split card (never the whole card).
/// CR: 716.3, 709.3, 601.3
#[test]
fn may_play_any_face() {
    let src = r#"(card "Test Heist" (cost {0}) (types instant)
        (spell (target q (players)) (as e (move (top-of-library q 1) :to exile))
          (effect :end-of-turn (affect e (may-play)))))
      (card "Test Knight" (cost {9}) (types creature) (pt 2 2)
        (adventure "Test Errand" (cost {0}) (types instant) (subtypes adventure) (spell (gain-life you 3))))
      (card "Test One // Test Two"
        (half "Test One" (cost {9}) (types instant) (spell (gain-life you 1)))
        (half "Test Two" (cost {0}) (types instant) (spell (gain-life you 3))))"#;
    for card in ["Test Knight", "Test One // Test Two"] {
        let mut d = tcg_harness::scenario_with(
            cards(src),
            Spec { hand: vec!["Test Heist"], ..Spec::default() },
            Spec { library: Some(vec![card; 30]), ..Spec::default() },
        );
        d.cast(P0, "Test Heist", &[TargetChoice::Player(P1)], vec![]);
        d.pass_until(settled);
        let find = |r: &Response| matches!(r, Response::Cast(_));
        let cast = legal(&d).into_iter().find(find).unwrap_or_else(|| panic!("{card}: not offered"));
        d.answer(cast);
        d.pay(vec![]);
        d.pass_until(settled);
        assert_eq!(d.game.life(P0), 23, "{card}");
    }
}

/// A modal double-faced card cast as its back face from exile, or prototyped, is that on the stack
/// and the battlefield (it entered as its front face for the back face's cost).
/// CR: 712.8b, 719.3b
#[test]
fn may_play_back_face_and_prototype() {
    let src = r#"(card "Test Heist" (cost {0}) (types instant)
        (spell (target q (players)) (as e (move (top-of-library q 1) :to exile))
          (effect :end-of-turn (affect e (may-play)))))
      (card "Test Front" (layout modal-dfc) (cost {9}) (types creature) (pt 1 1)
        (back-face "Test Back" (cost {0}) (types creature) (pt 7 7)))
      (card "Test Shape" (cost {9}) (types artifact creature) (pt 9 9) (prototype {0} 3 2))
      (card "Test Free" (cost {0}) (types instant)
        (spell (target q (players)) (as e (exile (top-of-library q 1))) (for-each c e (play-free c))))"#;
    for (spell, card, power) in
        [("Test Heist", "Test Front", 7), ("Test Heist", "Test Shape", 3), ("Test Free", "Test Front", 7)]
    {
        let mut d = tcg_harness::scenario_with(
            cards(src),
            Spec { hand: vec![spell], ..Spec::default() },
            Spec { library: Some(vec![card; 30]), ..Spec::default() },
        );
        d.cast(P0, spell, &[TargetChoice::Player(P1)], vec![]);
        for _ in 0..40 {
            match d.game.pending().map(|p| p.kind.clone()) {
                // The last way offered: the other face.
                Some(DecisionKind::ChooseNumber { reason: Reason::CastingCost, max, .. }) => {
                    d.answer(Response::Number(max))
                }
                Some(DecisionKind::Priority) if settled(&d.game) => {
                    match legal(&d).into_iter().find(|r| matches!(r, Response::Cast(_))) {
                        Some(c) if spell == "Test Heist" => {
                            d.answer(c);
                            d.pay(vec![]);
                        }
                        _ => break,
                    }
                }
                Some(DecisionKind::YesNo { .. }) => d.answer(Response::Bool(true)),
                Some(DecisionKind::ManaAbilities | DecisionKind::Pay { .. }) => d.pay(vec![]),
                _ => d.answer(Response::Pass),
            }
        }
        let powers: Vec<_> = d.game.battlefield().iter().filter_map(|&o| d.game.chars(o)?.power).collect();
        assert_eq!(powers, [power], "{spell} {card}");
    }
}

/// A creature that phases out, or whose controller changes, leaves combat: an attacker deals no
/// damage, and an attacker whose blocker left stays blocked.
/// CR: 506.4, 702.26b, 509.1h
#[test]
fn phasing_out_and_control_change_leave_combat() {
    let src = r#"(card "Test Cub" (cost {0}) (types creature) (pt 2 2))
      (card "Test Wall" (cost {0}) (types creature) (pt 0 5))
      (card "Test Fade" (cost {0}) (types instant) (spell (target t (permanents creature)) (phase-out t)))
      (card "Test Grab" (cost {0}) (types instant)
        (spell (target t (permanents creature)) (target q (players)) (effect :end-of-turn (affect t (control q)))))"#;
    for (spell, at_blocker) in [("Test Fade", false), ("Test Grab", false), ("Test Fade", true)] {
        let mut d = tcg_harness::scenario_with(
            cards(src),
            Spec { battlefield: vec!["Test Cub"], hand: vec![spell], ..Spec::default() },
            Spec { battlefield: vec!["Test Wall"], ..Spec::default() },
        );
        let [cub, wall] = ["Test Cub", "Test Wall"].map(|n| named(&d, n).unwrap());
        let declaring = |g: &Game, k: DeclareKind| {
            g.pending().is_some_and(|p| matches!(&p.kind, DecisionKind::Declare(x) if *x == k))
        };
        d.pass_until(|g| declaring(g, DeclareKind::Attackers));
        d.answer(Response::Attack { attacker: cub, defender: P1 });
        if at_blocker {
            d.pass_until(|g| declaring(g, DeclareKind::Blockers));
            d.answer(Response::Block { blocker: wall, attacker: cub });
        }
        let step = if at_blocker { Step::DeclareBlockers } else { Step::DeclareAttackers };
        d.pass_until(|g| {
            g.step() == Some(step) && g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Priority))
        });
        let t = TargetChoice::Object(if at_blocker { wall } else { cub });
        let targets = [t, TargetChoice::Player(P1)];
        d.cast(P0, spell, if spell == "Test Grab" { &targets[..] } else { &targets[..1] }, vec![]);
        d.pass_until(|g| g.step() == Some(Step::PostcombatMain) || g.turn_number() == 2);
        assert_eq!(d.game.life(P1), 20, "{spell} {at_blocker}");
    }
}

/// A player who can't search finds nothing in the library, whatever else the effect searches.
/// CR: 701.23a, 101.2
#[test]
fn cant_search_the_library_of_several_zones() {
    let src = r#"(card "Test Lock" (cost {0}) (types artifact) (static (affect (players) (cant-search))))
      (card "Test Dot" (cost {0}) (types instant) (spell (gain-life you 0)))"#;
    for lock in [false, true] {
        let mut field = vec!["Swamp"; 5];
        if lock {
            field.push("Test Lock");
        }
        let mut d = tcg_harness::scenario_with(
            cards(src),
            Spec { battlefield: field, hand: vec!["Surgical Extraction"], ..Spec::default() },
            Spec { graveyard: vec!["Test Dot"], library: Some(vec!["Test Dot"; 30]), ..Spec::default() },
        );
        let dot = d.game.view(Audience::Omniscient).players[1].graveyard[0].id;
        let s = d.find(P0, "Surgical Extraction", false);
        d.answer(Response::Cast(s));
        d.answer(Response::Target(TargetChoice::Object(dot)));
        d.pay(vec![]);
        d.pass_until(|g| g.pending().is_some_and(|p| !matches!(p.kind, DecisionKind::Priority)));
        let offered = legal(&d).iter().filter(|r| matches!(r, Response::Object(_))).count();
        // Locked: the graveyard and the seven cards of the hand.
        assert_eq!(offered, if lock { 8 } else { 31 }, "lock {lock}");
    }
}

/// Each rule an effect makes keeps its bindings: "attacks that player if able", "blocks target creature
/// if able", goaded by a player, "can't be countered by" a chosen color.
/// CR: 611.2d, 508.1d, 509.1c, 701.15b, 101.2
#[test]
fn combat_and_counter_rules_with_bindings() {
    let src = r#"(card "Test Lure" (cost {0}) (types instant)
        (spell (target t (permanents creature)) (target q (players)) (effect :end-of-turn (affect t (must-attack q)))))
      (card "Test Goad" (cost {0}) (types instant)
        (spell (target t (permanents creature)) (target q (players)) (effect :end-of-turn (affect t (goaded q)))))
      (card "Test Duel" (cost {0}) (types instant)
        (spell (target t (permanents creature)) (target u (permanents creature) :other-than t)
          (effect :end-of-turn (affect t (must-block u)))))
      (card "Test Shield" (cost {0}) (types instant)
        (spell (choose-color c :by you)
          (effect :end-of-turn (affect (spells (controlled-by you)) (cant-be-countered-by (color-is c))))))
      (card "Test No" (cost {0}) (types instant) (colors white) (spell (target s (spells any)) (counter s)))
      (card "Test Red No" (cost {0}) (types instant) (colors red) (spell (target s (spells any)) (counter s)))
      (card "Test Gain" (cost {0}) (types instant) (spell (gain-life you 5)))
      (card "Test Cub" (cost {0}) (types creature) (pt 2 2))
      (card "Test Wall" (cost {0}) (types creature) (pt 0 9))"#;
    let p2 = PlayerId(2);
    let declaring =
        |g: &Game, k: DeclareKind| g.pending().is_some_and(|p| matches!(&p.kind, DecisionKind::Declare(x) if *x == k));
    for (spell, named_player, want) in [("Test Lure", p2, p2), ("Test Goad", P1, p2)] {
        let mut d = tcg_harness::scenario_with_n(
            cards(src),
            vec![
                Spec { battlefield: vec!["Test Cub"], hand: vec![spell], ..Spec::default() },
                Spec::default(),
                Spec::default(),
            ],
            Options::default(),
        );
        let cub = named(&d, "Test Cub").unwrap();
        d.cast(P0, spell, &[TargetChoice::Object(cub), TargetChoice::Player(named_player)], vec![]);
        d.pass_until(|g| declaring(g, DeclareKind::Attackers));
        assert_eq!(legal(&d), [Response::Attack { attacker: cub, defender: want }], "{spell}");
    }
    // Must block.
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Test Cub"], hand: vec!["Test Duel"], ..Spec::default() },
        Spec { battlefield: vec!["Test Wall"], ..Spec::default() },
    );
    let [cub, wall] = ["Test Cub", "Test Wall"].map(|n| named(&d, n).unwrap());
    d.cast(P0, "Test Duel", &[TargetChoice::Object(wall), TargetChoice::Object(cub)], vec![]);
    d.pass_until(|g| declaring(g, DeclareKind::Attackers));
    d.answer(Response::Attack { attacker: cub, defender: P1 });
    d.pass_until(|g| declaring(g, DeclareKind::Blockers));
    assert_eq!(legal(&d), [Response::Block { blocker: wall, attacker: cub }]);
    // White (the first color) can't counter; red can.
    for (no, life) in [("Test No", 25), ("Test Red No", 20)] {
        let mut d = tcg_harness::scenario_with(
            cards(src),
            Spec { hand: vec!["Test Shield", "Test Gain", no], ..Spec::default() },
            Spec::default(),
        );
        d.cast(P0, "Test Gain", &[], vec![]);
        let gain = d.game.stack_top().unwrap();
        d.cast(P0, "Test Shield", &[], vec![]);
        d.pass_until(|g| g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::ChooseNumber { .. })));
        d.answer(Response::Number(0));
        d.cast(P0, no, &[TargetChoice::Object(gain)], vec![]);
        d.pass_until(settled);
        assert_eq!(d.game.life(P0), life, "{no}");
    }
}

/// "You may look at" a card exiled face down by another player: its controller sees it, its owner
/// doesn't; it can be played (Ixhel).
/// CR: 406.3, 609.4b
#[test]
fn look_at_a_card_another_player_exiled_face_down() {
    let src = r#"(card "Test Peek" (cost {0}) (types instant)
        (spell (target q (players)) (as e (together (move (top-of-library q 1) :to exile :face-down :cause exile)))
          (look-at you e) (effect :forever (affect e (may-play) (spend-mana-as any-color)))))
      (card "Test Cub" (cost {R}) (types creature) (pt 2 2))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Forest"], hand: vec!["Test Peek"], ..Spec::default() },
        Spec { library: Some(vec!["Test Cub"; 30]), ..Spec::default() },
    );
    d.cast(P0, "Test Peek", &[TargetChoice::Player(P1)], vec![]);
    d.pass_until(settled);
    let sees = |p| d.game.view(Audience::Player(p)).exile[0].card.is_some();
    assert!(sees(P0));
    assert!(!sees(P1));
    let cub = d.game.view(Audience::Omniscient).exile[0].id;
    assert!(legal(&d).contains(&Response::Cast(cub)));
}

/// A phased-out creature leaves the game with its owner; another player's Aura that phased out with
/// it phases in by itself in that player's untap step, attached to nothing, and is put into the
/// graveyard.
/// CR: 702.26k, 702.26g, 704.5m, 800.4a
#[test]
fn a_phased_out_host_leaves_the_game() {
    let mut d = tcg_harness::scenario_with_n(
        cards(AURAS),
        vec![
            Spec { hand: vec!["Bond", "Fade"], ..Spec::default() },
            Spec { battlefield: vec!["Bear"], ..Spec::default() },
            Spec::default(),
        ],
        Options::default(),
    );
    let bear = named(&d, "Bear").unwrap();
    d.cast(P0, "Bond", &[TargetChoice::Object(bear)], vec![]);
    d.pass_until(settled);
    d.cast(P0, "Fade", &[TargetChoice::Object(bear)], vec![]);
    d.pass_until(settled);
    d.game.concede(P1).unwrap();
    d.pass_until(|g| g.active_player() == P0 && g.turn_number() > 1 && g.step() == Some(Step::PrecombatMain));
    assert!(named(&d, "Bond").is_none() && named(&d, "Bear").is_none());
    let v = d.game.view(Audience::Omniscient);
    let bonds = |o: &&ObjectView| o.card.and_then(|c| d.game.db().get(c)).is_some_and(|c| c.name == "Bond");
    assert_eq!(v.players[0].graveyard.iter().filter(bonds).count(), 1);
}

/// A commander cast as its back face from the command zone is that face (712.8b).
/// CR: 712.8b, 903.8
#[test]
fn a_commander_cast_as_its_back_face() {
    let src = r#"(card "Test Chief" (layout modal-dfc) (cost {9}) (supertypes legendary) (types creature) (pt 1 1)
        (back-face "Test Banner" (cost {0}) (types artifact)))"#;
    let mut d = tcg_harness::scenario_with_n(
        cards(src),
        vec![Spec { commanders: vec!["Test Chief"], ..Spec::default() }, Spec::default()],
        Options {
            commander: Some(CommanderOptions { check_decks: false, ..CommanderOptions::default() }),
            ..Options::default()
        },
    );
    let chief = d.game.view(Audience::Omniscient).command[0].id;
    d.answer(Response::Cast(chief));
    d.pay(vec![]);
    d.pass_until(settled);
    assert!(named(&d, "Test Banner").is_some(), "the back face");
}

/// Found by the blind second conversion of 2026-11-24. Shirei: a creature that dies during an end step
/// returns at the next turn's end step. Spiteful Returned: the enchanted creature's defending player,
/// with several opponents. Geosurge: mana for spells doesn't pay for abilities.
/// CR: 603.7c, 400.7j, 802.2a, 106.6
#[test]
fn blind_conversion_fixes() {
    let src = r#"(card "Test Cub" (cost {0}) (types creature) (pt 1 1))
      (card "Test Zap" (cost {0}) (types instant) (spell (target t (permanents creature)) (destroy t)))
      (card "Test Robot" (cost {0}) (types artifact) (activated (cost {R}) (gain-life you 1)))
      (card "Test Toy" (cost {R}) (types artifact))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Shirei, Shizo's Caretaker", "Test Cub"], hand: vec!["Test Zap"], ..Spec::default() },
        Spec::default(),
    );
    d.pass_until(|g| g.step() == Some(Step::End) && g.pending().is_some_and(|p| p.decider == P0));
    let cub = named(&d, "Test Cub").unwrap();
    d.cast(P0, "Test Zap", &[TargetChoice::Object(cub)], vec![]);
    play_until(&mut d, 3, P0, true);
    assert!(named(&d, "Test Cub").is_some(), "returned at the next end step");
    // Spiteful Returned.
    let p2 = PlayerId(2);
    let mut d = tcg_harness::scenario_with_n(
        cards(src),
        vec![
            Spec {
                battlefield: [vec!["Swamp"; 4], vec!["Test Cub"]].concat(),
                hand: vec!["Spiteful Returned"],
                ..Spec::default()
            },
            Spec::default(),
            Spec::default(),
        ],
        Options::default(),
    );
    let cub = named(&d, "Test Cub").unwrap();
    bestow(&mut d, "Spiteful Returned", cub);
    d.pass_until(settled);
    d.pass_until(|g| g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Declare(DeclareKind::Attackers))));
    d.answer(Response::Attack { attacker: cub, defender: p2 });
    d.pass_until(|g| g.step() == Some(Step::PostcombatMain));
    assert_eq!((d.game.life(P1), d.game.life(p2)), (20, 16), "2 from the trigger, 2 from the attack");
    // Geosurge.
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: [vec!["Mountain"; 4], vec!["Test Robot"]].concat(),
            hand: vec!["Geosurge", "Test Toy"],
            ..Spec::default()
        },
        Spec::default(),
    );
    d.cast(P0, "Geosurge", &[], vec![]);
    d.pass_until(settled);
    assert!(can_cast_now(&d, P0, "Test Toy"));
    let robot = named(&d, "Test Robot").unwrap();
    assert!(!legal(&d).iter().any(|r| matches!(r, Response::Activate { source, .. } if *source == robot)));
}

/// Blitz: haste, sacrificed at the next end step, a card drawn as it dies; not if cast normally, and
/// not sacrificed once another player controls it. From the command zone, and for another player who
/// may play the card. Dash from the command zone too.
/// CR: 702.152a, 702.109a, 118.9, 701.21a
#[test]
fn blitz() {
    let src = r#"(card "Test Thug" (cost {1}{R}) (types creature) (pt 3 3) (keyword blitz (cost {R})))
      (card "Test Boss" (cost {9}) (supertypes legendary) (types creature) (pt 3 3) (keyword blitz (cost {R})))
      (card "Test Racer" (cost {9}) (supertypes legendary) (types creature) (pt 3 3) (keyword dash {R}))
      (card "Test Give" (cost {0}) (types instant)
        (spell (target t (permanents creature)) (target q (players)) (effect :forever (affect t (control q)))))
      (card "Test Heist" (cost {0}) (types instant)
        (spell (target q (players)) (as e (move (top-of-library q 1) :to exile))
          (effect :end-of-turn (affect e (may-play)))))"#;
    let cast = |d: &mut Driver, o: ObjectId, last: bool| {
        d.answer(Response::Cast(o));
        if let DecisionKind::ChooseNumber { reason: Reason::CastingCost, max, .. } = d.pending() {
            let n = if last { max } else { 0 };
            d.answer(Response::Number(n));
        }
        d.pay(vec![]);
        d.pass_until(settled);
    };
    let hand = |d: &Driver| d.game.view(Audience::Omniscient).players[0].hand.len();
    for (blitzed, given) in [(true, false), (false, false), (true, true)] {
        let mut d = tcg_harness::scenario_with(
            cards(src),
            Spec { battlefield: vec!["Mountain", "Mountain"], hand: vec!["Test Thug", "Test Give"], ..Spec::default() },
            Spec::default(),
        );
        let o = d.find(P0, "Test Thug", false);
        cast(&mut d, o, blitzed);
        let thug = named(&d, "Test Thug").unwrap();
        assert_eq!(d.game.chars(thug).unwrap().has("haste"), blitzed);
        if given {
            d.cast(P0, "Test Give", &[TargetChoice::Object(thug), TargetChoice::Player(P1)], vec![]);
            d.pass_until(settled);
        }
        let before = hand(&d);
        d.pass_until(|g| g.step() == Some(Step::End) && g.pending().is_some_and(|p| p.decider == P0) && settled(g));
        let gone = blitzed && !given;
        assert_eq!(named(&d, "Test Thug").is_none(), gone, "{blitzed} {given}");
        assert_eq!(hand(&d), before + usize::from(gone), "a card drawn as it died");
    }
    for commander in ["Test Boss", "Test Racer"] {
        let mut d = tcg_harness::scenario_with_n(
            cards(src),
            vec![
                Spec { battlefield: vec!["Mountain"], commanders: vec![commander], ..Spec::default() },
                Spec::default(),
            ],
            Options {
                commander: Some(CommanderOptions { check_decks: false, ..CommanderOptions::default() }),
                ..Options::default()
            },
        );
        let o = d.game.view(Audience::Omniscient).command[0].id;
        assert!(legal(&d).contains(&Response::Cast(o)), "{commander}");
        cast(&mut d, o, true);
        assert!(named(&d, commander).is_some());
        play_until(&mut d, 2, P0, false);
        assert!(named(&d, commander).is_none(), "{commander}");
    }
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Mountain"], hand: vec!["Test Heist"], ..Spec::default() },
        Spec { library: Some(vec!["Test Boss"; 30]), ..Spec::default() },
    );
    d.cast(P0, "Test Heist", &[TargetChoice::Player(P1)], vec![]);
    d.pass_until(settled);
    let o = d.game.view(Audience::Omniscient).exile[0].id;
    assert!(legal(&d).contains(&Response::Cast(o)), "another player's card");
}

/// Other replacements of how a blitzed permanent enters apply too: counters and
/// tapped. Wave of Rats, dead after it dealt combat damage to a player, returns.
/// CR: 702.152a, 614.12, 616.1, 603.4
#[test]
fn blitz_with_other_enters_replacements() {
    let src = r#"(card "Test Thug" (cost {9}) (types creature) (pt 3 3) (keyword blitz (cost {R})))
      (card "Test Camp" (cost {0}) (types enchantment)
        (static (replace (enters _ (and creature (controlled-by you))) (modify (with-counters +1/+1 1)))))
      (card "Test Mud" (cost {0}) (types enchantment)
        (static (replace (enters _ creature) (modify tapped))))
      (card "Test Zap" (cost {0}) (types instant) (spell (target t (permanents creature)) (destroy t)))"#;
    for other in ["Test Camp", "Test Mud"] {
        let mut d = tcg_harness::scenario_with(
            cards(src),
            Spec { battlefield: vec!["Mountain", other], hand: vec!["Test Thug"], ..Spec::default() },
            Spec::default(),
        );
        let o = d.find(P0, "Test Thug", false);
        d.answer(Response::Cast(o));
        d.pay(vec![]);
        for _ in 0..20 {
            if settled(&d.game) && matches!(d.pending(), DecisionKind::Priority) {
                break;
            }
            let l = legal(&d);
            let r = if l.contains(&Response::Pass) { Response::Pass } else { l[0].clone() };
            d.answer(r);
        }
        let thug = named(&d, "Test Thug").unwrap();
        let v = d.game.view(Audience::Omniscient);
        let tapped = v.battlefield.iter().find(|o| o.id == thug).unwrap().tapped;
        assert_eq!(
            (d.game.chars(thug).unwrap().power, tapped),
            if other == "Test Camp" { (Some(4), false) } else { (Some(3), true) },
            "{other}"
        );
        assert!(d.game.chars(thug).unwrap().has("haste"));
        d.pass_until(|g| g.step() == Some(Step::End) && settled(g) && g.pending().is_some_and(|p| p.decider == P0));
        assert!(named(&d, "Test Thug").is_none(), "{other}: sacrificed");
    }
    for attacks in [true, false] {
        let mut d = tcg_harness::scenario_with(
            cards(src),
            Spec { battlefield: vec!["Wave of Rats"], hand: vec!["Test Zap"], ..Spec::default() },
            Spec::default(),
        );
        let rats = named(&d, "Wave of Rats").unwrap();
        if attacks {
            d.pass_until(|g| {
                g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Declare(DeclareKind::Attackers)))
            });
            d.answer(Response::Attack { attacker: rats, defender: P1 });
        }
        d.pass_until(|g| g.step() == Some(Step::PostcombatMain));
        d.cast(P0, "Test Zap", &[TargetChoice::Object(rats)], vec![]);
        d.pass_until(settled);
        assert_eq!(named(&d, "Wave of Rats").is_some(), attacks);
    }
}

/// Cryptek returns the creature that died (the card it became). Mimic Vat, whose trigger's card was
/// exiled in response, doesn't return the cards it already holds ("if you do").
/// CR: 400.7j, 608.2c
#[test]
fn cryptek_and_mimic_vat() {
    let src = r#"(card "Test Robot" (cost {0}) (types artifact creature) (pt 2 2))
      (card "Test Zap" (cost {0}) (types instant) (spell (target t (permanents creature)) (destroy t)))
      (card "Test Erase" (cost {0}) (types instant) (spell (target c (cards-in (players) graveyard creature)) (exile c)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Swamp", "Swamp", "Cryptek", "Test Robot"],
            hand: vec!["Test Zap"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let [cryptek, robot] = ["Cryptek", "Test Robot"].map(|n| named(&d, n).unwrap());
    d.activate(cryptek);
    d.answer(Response::Target(TargetChoice::Object(robot)));
    d.pay(vec![]);
    d.pass_until(settled);
    d.cast(P0, "Test Zap", &[TargetChoice::Object(robot)], vec![]);
    d.pass_until(settled);
    assert!(named(&d, "Test Robot").is_some(), "returned");
    // Mimic Vat.
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Mimic Vat", "Test Robot", "Grizzly Bears"],
            hand: vec!["Test Zap", "Test Zap", "Test Erase"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let [robot, bears] = ["Test Robot", "Grizzly Bears"].map(|n| named(&d, n).unwrap());
    let yes = |d: &mut Driver| {
        for _ in 0..20 {
            match d.game.pending().map(|p| p.kind.clone()) {
                Some(DecisionKind::YesNo { .. }) => d.answer(Response::Bool(true)),
                _ if settled(&d.game) => break,
                _ => d.answer(Response::Pass),
            }
        }
    };
    d.cast(P0, "Test Zap", &[TargetChoice::Object(robot)], vec![]);
    yes(&mut d);
    assert_eq!(d.game.view(Audience::Omniscient).exile.len(), 1, "imprinted");
    d.cast(P0, "Test Zap", &[TargetChoice::Object(bears)], vec![]);
    // The Zap resolves; the Vat's trigger is on the stack: the Bears are exiled in response.
    d.pass_until(|g| g.stack_len() == 1 && named_in_graveyard(g, "Grizzly Bears").is_some());
    let card = named_in_graveyard(&d.game, "Grizzly Bears").unwrap();
    d.cast(P0, "Test Erase", &[TargetChoice::Object(card)], vec![]);
    yes(&mut d);
    assert_eq!(d.game.view(Audience::Omniscient).exile.len(), 2, "the Robot stays imprinted");
}

fn named_in_graveyard(g: &Game, name: &str) -> Option<ObjectId> {
    g.view(Audience::Omniscient).players[0]
        .graveyard
        .iter()
        .find(|o| o.card.and_then(|c| g.db().get(c)).is_some_and(|c| c.name == name))
        .map(|o| o.id)
}

/// Identity Thief copies the exiled creature's copiable values, not what effects and counters made it.
/// CR: 707.2, 608.2h
#[test]
fn identity_thief_copies_copiable_values() {
    let src = r#"(card "Test Cub" (cost {0}) (types creature) (pt 2 2))
      (card "Test Grow" (cost {0}) (types instant)
        (spell (target t (permanents creature)) (put-counters t +1/+1 3)
          (effect :end-of-turn (affect t (modify-pt 2 2) (add-ability (keyword flying))))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Identity Thief"], hand: vec!["Test Grow"], ..Spec::default() },
        Spec { battlefield: vec!["Test Cub"], ..Spec::default() },
    );
    let [thief, cub] = ["Identity Thief", "Test Cub"].map(|n| named(&d, n).unwrap());
    d.cast(P0, "Test Grow", &[TargetChoice::Object(cub)], vec![]);
    d.pass_until(settled);
    d.pass_until(|g| g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Declare(DeclareKind::Attackers))));
    d.answer(Response::Attack { attacker: thief, defender: P1 });
    for _ in 0..20 {
        match d.game.pending().map(|p| p.kind.clone()) {
            Some(DecisionKind::ChooseTarget { .. }) => d.answer(Response::Target(TargetChoice::Object(cub))),
            Some(DecisionKind::YesNo { .. }) => d.answer(Response::Bool(true)),
            Some(DecisionKind::Declare(_)) => d.answer(Response::Done),
            _ if d.game.chars(thief).is_some_and(|c| c.name == "Test Cub") => break,
            _ => d.answer(Response::Pass),
        }
    }
    let c = d.game.chars(thief).unwrap();
    assert_eq!((c.name.to_string(), c.power, c.has("flying")), ("Test Cub".to_string(), Some(2), false));
}

/// A player can't sacrifice a permanent they don't control: "sacrifice this" does nothing once another
/// player controls it.
/// CR: 701.21a
#[test]
fn sacrifice_this_needs_control() {
    let src = r#"(card "Test Wagon" (cost {0}) (types artifact)
        (triggered (step-begins end :of you) (sacrifice this)))
      (card "Test Give" (cost {0}) (types instant)
        (spell (target t (permanents artifact)) (target q (players)) (effect :forever (affect t (control q)))))"#;
    for give in [false, true] {
        let mut d = tcg_harness::scenario_with(
            cards(src),
            Spec { battlefield: vec!["Test Wagon"], hand: vec!["Test Give"], ..Spec::default() },
            Spec::default(),
        );
        let wagon = named(&d, "Test Wagon").unwrap();
        d.pass_until(|g| g.step() == Some(Step::End) && g.stack_len() == 1);
        if give {
            d.cast(P0, "Test Give", &[TargetChoice::Object(wagon), TargetChoice::Player(P1)], vec![]);
        }
        d.pass_until(settled);
        assert_eq!(named(&d, "Test Wagon").is_some(), give);
    }
}

/// Kroxa: an opponent who discards a nonland card loses nothing; one who discards a land loses 3.
/// CR: 101.4, 608.2c
#[test]
fn kroxa_discards() {
    for (card, life) in [("Grizzly Bears", 20), ("Plains", 17)] {
        let mut d = tcg_harness::scenario_with(
            vec![],
            Spec {
                battlefield: vec!["Swamp", "Mountain"],
                hand: vec!["Kroxa, Titan of Death's Hunger"],
                ..Spec::default()
            },
            Spec { hand: vec!["Grizzly Bears"], ..Spec::default() },
        );
        let chosen = d.find(P1, card, false);
        d.cast(P0, "Kroxa, Titan of Death's Hunger", &[], vec![]);
        for _ in 0..40 {
            if settled(&d.game) && matches!(d.pending(), DecisionKind::Priority) {
                break;
            }
            let l = legal(&d);
            let r = if l.contains(&Response::Object(chosen)) {
                Response::Object(chosen)
            } else if l.contains(&Response::Pass) {
                Response::Pass
            } else {
                l[0].clone()
            };
            d.answer(r);
        }
        assert_eq!(d.game.life(P1), life, "{card}");
        assert!(named(&d, "Kroxa, Titan of Death's Hunger").is_none());
    }
}

/// A "one or more" trigger triggers an additional time if any event of its batch is one the effect names,
/// whichever comes first.
/// CR: 603.2d
#[test]
fn batch_trigger_doubled_by_any_event() {
    for order in
        ["(union (permanents artifact) (permanents creature))", "(union (permanents creature) (permanents artifact))"]
    {
        let src = format!(
            r#"(card "Doubler" (cost {{0}}) (types enchantment)
                (static (trigger-mod (dies _ creature) :of (permanents (controlled-by you)) (additional 1))))
              (card "Mourner" (cost {{0}}) (types enchantment)
                (triggered (one-or-more (moves _ (controlled-by you) :from battlefield :to graveyard)) (gain-life you 1)))
              (card "Rock" (cost {{0}}) (types artifact))
              (card "Beast" (cost {{0}}) (types creature) (pt 2 2))
              (card "Test Zap" (cost {{0}}) (types instant) (spell (destroy {order})))"#
        );
        let mut d = tcg_harness::scenario_with(
            cards(&src),
            Spec {
                battlefield: vec!["Doubler", "Mourner", "Rock", "Beast"],
                hand: vec!["Test Zap"],
                ..Spec::default()
            },
            Spec::default(),
        );
        d.cast(P0, "Test Zap", &[], vec![]);
        d.pass_until(settled);
        assert_eq!(d.game.life(P0), 22, "{order}");
    }
}

/// A `together` inside another is part of its one event (Ezuri's Predation: the fights are
/// simultaneous), and a source with lifelink gains once for all the damage of one event.
/// CR: 608.2e, 702.15e, 120.3f
#[test]
fn nested_together_is_one_event() {
    let src = r#"(card "Giver" (cost {0}) (types creature) (pt 1 1) (keyword lifelink)
        (activated (cost {0}) :once-each-turn
          (together (for-each p (opponents) (together (damage this 1 p)))
                    (for-each c (permanents (and creature (controlled-by (opponents)))) (together (damage this 1 c)))))
        (triggered (gains-life you) (for-each q (opponents) (lose-life q 10))))
      (card "Wall" (cost {0}) (types creature) (pt 0 5))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Giver"], ..Spec::default() },
        Spec { battlefield: vec!["Wall", "Wall"], ..Spec::default() },
    );
    let activate = legal(&d).into_iter().find(|r| matches!(r, Response::Activate { .. })).expect("activate");
    d.answer(activate);
    d.pass_until(settled);
    assert_eq!(d.game.life(P0), 23);
    assert_eq!(d.game.life(P1), 20 - 1 - 10, "one life gain event");
}
