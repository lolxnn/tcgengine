//! Innistrad: double-faced cards (712), transforming (701.27), last turn's history.

use tcg_harness::{P0, P1, Spec, scenario};
use tcg_kernel::*;

fn pending(g: &Game, f: impl Fn(&DecisionKind) -> bool) -> bool {
    g.pending().is_some_and(|p| f(&p.kind))
}

fn main_of(d: &mut tcg_harness::Driver, p: PlayerId) {
    d.pass_until(|g| {
        g.active_player() == p
            && g.step() == Some(Step::PrecombatMain)
            && g.stack_len() == 0
            && g.pending().is_some_and(|x| x.decider == p && matches!(x.kind, DecisionKind::Priority))
    });
}

/// A werewolf transforms at an upkeep after a turn with no spells, and back after a turn in
/// which a player cast two; it stays the same object, with the front face's mana value.
/// CR: 701.27a, 701.27c, 712.6c, 712.6d, 613.7g
#[test]
fn werewolf_transforms_and_back() {
    let mut d = scenario(
        Spec { battlefield: vec!["Gatstaf Shepherd"], ..Spec::default() },
        Spec { battlefield: vec!["Mountain", "Mountain"], hand: vec!["Shock", "Shock"], ..Spec::default() },
    );
    let wolf = d.find(P0, "Gatstaf Shepherd", true);
    main_of(&mut d, P1);
    let c = d.game.chars(wolf).expect("the same object");
    assert_eq!((c.name.as_str(), c.power, c.toughness), ("Gatstaf Howler", Some(3), Some(3)));
    assert!(c.has("intimidate"));
    assert_eq!(c.mana_value, 2, "the front face's mana value");
    d.cast(P1, "Shock", &[TargetChoice::Player(P0)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    d.cast(P1, "Shock", &[TargetChoice::Player(P0)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    main_of(&mut d, P0);
    let c = d.game.chars(wolf).expect("the same object");
    assert_eq!((c.name.as_str(), c.power), ("Gatstaf Shepherd", Some(2)), "two spells last turn: back");
}

/// "If no spells were cast last turn" is false on the first turn: there was no last turn (owner
/// decision 2026-11-23; the CR doesn't say). The werewolf transforms at the second turn's upkeep.
/// CR: 701.27a
#[test]
fn no_last_turn_on_turn_one() {
    let mut d = tcg_harness::scenario_start(
        Spec { battlefield: vec!["Sage of Ancient Lore"], ..Spec::default() },
        Spec::default(),
    );
    let sage = d.find(P0, "Sage of Ancient Lore", true);
    main_of(&mut d, P0);
    assert_eq!(d.game.turn_number(), 1);
    assert_eq!(d.game.chars(sage).unwrap().name, "Sage of Ancient Lore", "no last turn on turn 1");
    main_of(&mut d, P1);
    assert_eq!(d.game.chars(sage).unwrap().name, "Werewolf of Ancient Hunger", "no spells in turn 1");
}

/// Delver of Secrets: reveal an instant on top of the library, transform.
/// CR: 701.27, 712.6d
#[test]
fn delver_transforms() {
    let mut d = scenario(
        Spec { battlefield: vec!["Delver of Secrets"], library: Some(vec!["Shock"; 30]), ..Spec::default() },
        Spec::default(),
    );
    let delver = d.find(P0, "Delver of Secrets", true);
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::YesNo { .. })));
    d.answer(Response::Bool(true));
    d.pass_until(|g| g.stack_len() == 0);
    let c = d.game.chars(delver).expect("delver");
    assert_eq!((c.name.as_str(), c.power, c.toughness), ("Insectile Aberration", Some(3), Some(2)));
    assert!(c.has("flying"));
}

fn legal(d: &tcg_harness::Driver) -> Vec<Response> {
    let mut out = Vec::new();
    d.game.legal(&mut out);
    out
}

/// "Enchant player": the Aura spell targets a player and enchants them; its static ability
/// reads the enchanted player.
/// CR: 303.4a, 303.4f, 702.5d
#[test]
fn curse_enchants_a_player() {
    let mut d = scenario(
        Spec { battlefield: vec!["Swamp"; 5], hand: vec!["Curse of Death's Hold"], ..Spec::default() },
        Spec { battlefield: vec!["Runeclaw Bear"], ..Spec::default() },
    );
    let bear = d.find(P1, "Runeclaw Bear", true);
    d.cast(P0, "Curse of Death's Hold", &[TargetChoice::Player(P1)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let v = d.game.view(Audience::Omniscient);
    let curse = v.battlefield.iter().find(|o| o.attached_player.is_some()).expect("on the battlefield");
    assert_eq!(curse.attached_player, Some(P1));
    let c = d.game.chars(bear).expect("bear");
    assert_eq!((c.power, c.toughness), (Some(1), Some(1)));
}

/// "You have hexproof"; "destroy all Curses attached to you".
/// CR: 702.11c, 303.4
#[test]
fn player_hexproof_and_curses_attached_to_you() {
    let mut d = scenario(
        Spec { battlefield: vec!["Swamp"; 5], hand: vec!["Curse of Death's Hold"], ..Spec::default() },
        Spec { battlefield: vec!["Island"; 4], hand: vec!["Witchbane Orb"], ..Spec::default() },
    );
    d.cast(P0, "Curse of Death's Hold", &[TargetChoice::Player(P1)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    main_of(&mut d, P1);
    d.cast(P1, "Witchbane Orb", &[], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let v = d.game.view(Audience::Omniscient);
    assert!(v.battlefield.iter().all(|o| o.attached_player.is_none()), "the Curse is destroyed");
    // P1 has hexproof now: P0's Shock can target only P0.
    let mut d2 = scenario(
        Spec { battlefield: vec!["Mountain"], hand: vec!["Shock"], ..Spec::default() },
        Spec { battlefield: vec!["Witchbane Orb"], ..Spec::default() },
    );
    let shock = d2.find(P0, "Shock", false);
    d2.answer(Response::Cast(shock));
    let DecisionKind::ChooseTarget { among, .. } = d2.pending() else { panic!("{:?}", d2.pending()) };
    assert!(!among.contains(&TargetChoice::Player(P1)), "hexproof: {among:?}");
    assert!(among.contains(&TargetChoice::Player(P0)));
    let _ = legal(&d2);
}

/// "Put it onto the battlefield attached to target player": an Aura put onto the battlefield
/// without being cast, attached to a player.
/// CR: 303.4f
#[test]
fn curse_put_onto_the_battlefield_attached_to_a_player() {
    let mut d = scenario(
        Spec {
            battlefield: vec!["Bitterheart Witch", "Mountain"],
            hand: vec!["Shock"],
            library: Some([vec!["Curse of Death's Hold"; 2], vec!["Plains"; 28]].concat()),
            ..Spec::default()
        },
        Spec::default(),
    );
    let witch = d.find(P0, "Bitterheart Witch", true);
    d.cast(P0, "Shock", &[TargetChoice::Object(witch)], vec![]);
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::ChooseTarget { .. })));
    d.answer(Response::Target(TargetChoice::Player(P1)));
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::YesNo { .. })));
    d.answer(Response::Bool(true));
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::ChooseObject { .. })));
    let DecisionKind::ChooseObject { from, .. } = d.pending() else { unreachable!() };
    d.answer(Response::Object(from[0]));
    if legal(&d).contains(&Response::Done) {
        d.answer(Response::Done);
    }
    d.pass_until(|g| g.stack_len() == 0);
    let v = d.game.view(Audience::Omniscient);
    assert!(v.battlefield.iter().any(|o| o.attached_player == Some(P1)), "the Curse enchants P1");
}

/// "Return two cards at random from your graveyard": chosen with the game's seeded generator
/// (the same seed, the same cards).
/// CR: 701.9b
#[test]
fn cards_at_random() {
    let run = || {
        let mut d = scenario(
            Spec {
                battlefield: vec!["Forest"; 4],
                hand: vec!["Make a Wish"],
                graveyard: vec!["Runeclaw Bear", "Shock", "Siege Mastodon", "Doom Blade"],
                ..Spec::default()
            },
            Spec::default(),
        );
        d.cast(P0, "Make a Wish", &[], vec![]);
        d.pass_until(|g| g.stack_len() == 0);
        let v = d.game.view(Audience::Omniscient);
        let mut hand: Vec<String> =
            v.players[0].hand.iter().filter_map(|o| d.game.chars(o.id).map(|c| c.name.clone())).collect();
        hand.sort();
        (hand, v.players[0].graveyard.len())
    };
    let (hand, graveyard) = run();
    assert_eq!(graveyard, 3, "two returned, Make a Wish itself added: {hand:?}");
    assert_eq!(run().0, hand, "deterministic");
}

/// "Whenever you cast a spell from your graveyard": a flashback cast triggers it, a cast from
/// the hand doesn't.
/// CR: 601.2a, 702.34a
#[test]
fn cast_from_graveyard_trigger() {
    let mut d = scenario(
        Spec {
            battlefield: [vec!["Burning Vengeance"], vec!["Mountain"; 2], vec!["Island"; 3]].concat(),
            hand: vec!["Shock"],
            graveyard: vec!["Desperate Ravings"],
            ..Spec::default()
        },
        Spec::default(),
    );
    d.cast(P0, "Shock", &[TargetChoice::Player(P1)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(d.game.view(Audience::Omniscient).players[1].life, 18, "from the hand: no trigger");
    let ravings = d.game.view(Audience::Omniscient).players[0].graveyard[0].id;
    d.answer(Response::Cast(ravings));
    d.pay(vec![]);
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::ChooseTarget { .. })));
    d.answer(Response::Target(TargetChoice::Player(P1)));
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(d.game.view(Audience::Omniscient).players[1].life, 16, "flashback: 2 damage");
}

/// "As an additional cost to cast this spell, exile a creature card from your graveyard" on a
/// creature: it can't be cast without one, and casting it exiles one.
/// CR: 118.8, 601.2f
#[test]
fn additional_cost_on_a_permanent_spell() {
    let d = scenario(
        Spec { battlefield: vec!["Island"; 3], hand: vec!["Stitched Drake"], ..Spec::default() },
        Spec::default(),
    );
    let drake = d.find(P0, "Stitched Drake", false);
    assert!(!legal(&d).contains(&Response::Cast(drake)), "no creature card to exile");
    let mut d = scenario(
        Spec {
            battlefield: vec!["Island"; 3],
            hand: vec!["Stitched Drake"],
            graveyard: vec!["Runeclaw Bear"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let drake = d.find(P0, "Stitched Drake", false);
    d.answer(Response::Cast(drake));
    let bear = d.game.view(Audience::Omniscient).players[0].graveyard[0].id;
    d.pay(vec![Response::Object(bear)]);
    d.pass_until(|g| g.stack_len() == 0);
    let v = d.game.view(Audience::Omniscient);
    assert!(v.players[0].graveyard.is_empty() && v.exile.len() == 1, "the Bear is exiled");
    assert!(v.battlefield.iter().any(|o| d.game.chars(o.id).is_some_and(|c| c.name == "Stitched Drake")));
}

/// "Create a 4/4 … Angel … that's tapped and attacking. Exile that token at end of combat."
/// CR: 508.4
#[test]
fn token_enters_tapped_and_attacking() {
    let mut d = scenario(Spec { battlefield: vec!["Geist of Saint Traft"], ..Spec::default() }, Spec::default());
    let geist = d.find(P0, "Geist of Saint Traft", true);
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::Declare(DeclareKind::Attackers))));
    d.answer(Response::Attack { attacker: geist, defender: P1 });
    if legal(&d).contains(&Response::Done) {
        d.answer(Response::Done);
    }
    d.pass_until(|g| g.step() == Some(Step::CombatDamage) || g.step() == Some(Step::EndOfCombat));
    let v = d.game.view(Audience::Omniscient);
    let angel = v.battlefield.iter().find(|o| d.game.chars(o.id).is_some_and(|c| c.name == "Angel"));
    assert!(angel.is_some_and(|a| a.tapped && a.attacking), "tapped and attacking");
    d.pass_until(|g| g.step() == Some(Step::PostcombatMain));
    let v = d.game.view(Audience::Omniscient);
    assert_eq!(v.players[1].life, 14, "2 from Geist, 4 from the Angel");
    assert!(!v.battlefield.iter().any(|o| d.game.chars(o.id).is_some_and(|c| c.name == "Angel")), "exiled");
}

/// "If you would draw a card while your library has no cards in it, you win the game instead."
/// CR: 104.2b, 614.1a
#[test]
fn win_the_game_instead_of_drawing() {
    let mut d = scenario(
        Spec { battlefield: vec!["Laboratory Maniac"], library: Some(vec![]), ..Spec::default() },
        Spec::default(),
    );
    d.pass_until(|g| g.outcome().is_some());
    assert_eq!(d.game.outcome(), Some(Outcome::Win(P0)));
}

/// "Exchange your life total with this creature's toughness": both values swap; a toughness
/// effect sets toughness only.
/// CR: 701.12a, 701.12g
#[test]
fn exchange_life_and_toughness() {
    let mut d = scenario(Spec { battlefield: vec!["Tree of Redemption"], ..Spec::default() }, Spec::default());
    let tree = d.find(P0, "Tree of Redemption", true);
    d.activate(tree);
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(d.game.view(Audience::Omniscient).players[0].life, 13);
    let c = d.game.chars(tree).expect("tree");
    assert_eq!((c.power, c.toughness), (Some(0), Some(20)));
}

/// "Two target players exchange life totals" is all or nothing: a player who can't gain life
/// can't be given a higher total, so neither total changes (Profane Transfusion's ruling).
/// Without that, each takes the other's previous total.
/// CR: 701.12a, 701.12c, 119.7
#[test]
fn exchange_life_totals_all_or_nothing() {
    let run = |burn: &str| {
        let mut d = scenario(
            Spec {
                battlefield: [vec!["Mountain"; 8], vec!["Soul Conduit"]].concat(),
                hand: vec![burn],
                ..Spec::default()
            },
            Spec::default(),
        );
        d.cast(P0, burn, &[TargetChoice::Player(P1)], vec![]);
        d.pass_until(|g| g.stack_len() == 0);
        let conduit = d.find(P0, "Soul Conduit", true);
        d.activate(conduit);
        d.answer(Response::Target(TargetChoice::Player(P0)));
        d.answer(Response::Target(TargetChoice::Player(P1)));
        d.pay(vec![]);
        d.pass_until(|g| g.stack_len() == 0);
        let v = d.game.view(Audience::Omniscient);
        (v.players[0].life, v.players[1].life)
    };
    // Shock: 20 and 18 become 18 and 20.
    assert_eq!(run("Shock"), (18, 20));
    // Skullcrack: P1 (17) can't gain life this turn, so no exchange.
    assert_eq!(run("Skullcrack"), (20, 17));
}

/// "Return target permanent and all other permanents with the same name": the union of the
/// target and the permanents with its name holds the target once, so it moves once; both bears
/// return.
/// CR: 400.7, 701.1
#[test]
fn a_union_holds_each_object_once() {
    let mut d = scenario(
        Spec { battlefield: vec!["Island", "Island"], hand: vec!["Echoing Truth"], ..Spec::default() },
        Spec { battlefield: vec!["Runeclaw Bear", "Runeclaw Bear"], ..Spec::default() },
    );
    let bear = d.find(P1, "Runeclaw Bear", true);
    let hand = d.game.view(Audience::Omniscient).players[1].hand.len();
    d.cast(P0, "Echoing Truth", &[TargetChoice::Object(bear)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let v = d.game.view(Audience::Omniscient);
    assert_eq!(v.battlefield.iter().filter(|o| o.controller == P1).count(), 0);
    assert_eq!(v.players[1].hand.len(), hand + 2);
}

/// "Costs {1} less for each creature on the battlefield": a cost reduction by an expression.
/// CR: 601.2f
#[test]
fn cost_reduction_by_count() {
    let d = scenario(
        Spec {
            battlefield: [vec!["Runeclaw Bear"; 4], vec!["Mountain"; 5]].concat(),
            hand: vec!["Blasphemous Act"],
            ..Spec::default()
        },
        Spec { battlefield: vec!["Runeclaw Bear"; 4], ..Spec::default() },
    );
    let act = d.find(P0, "Blasphemous Act", false);
    assert!(legal(&d).contains(&Response::Cast(act)), "{{8}}{{R}} minus 8 = {{R}}");
}

/// "Exile it instead of putting it into its owner's graveyard."
/// CR: 701.6a
#[test]
fn counter_into_exile() {
    let mut d = scenario(
        Spec { battlefield: vec!["Island"; 3], hand: vec!["Dissipate"], ..Spec::default() },
        Spec { battlefield: vec!["Mountain"], hand: vec!["Shock"], ..Spec::default() },
    );
    d.answer(Response::Pass);
    d.cast(P1, "Shock", &[TargetChoice::Player(P0)], vec![]);
    while d.decider() != P0 {
        d.answer(Response::Pass);
    }
    let shock = d.game.view(Audience::Omniscient).stack[0].id;
    d.cast(P0, "Dissipate", &[TargetChoice::Object(shock)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let v = d.game.view(Audience::Omniscient);
    assert!(v.players[1].graveyard.is_empty() && v.exile.len() == 1, "the Shock is exiled");
    assert_eq!(v.players[0].life, 20);
}

/// "{T}, Mill a card: Add {C}": mill as a cost, of a mana ability.
/// CR: 701.17a, 605.1a
#[test]
fn mill_as_a_cost() {
    let mut d = scenario(
        Spec { battlefield: vec!["Deranged Assistant"], hand: vec!["Memnite"], ..Spec::default() },
        Spec::default(),
    );
    let library = d.game.view(Audience::Omniscient).players[0].library;
    let assistant = d.find(P0, "Deranged Assistant", true);
    let mana = legal(&d)
        .into_iter()
        .find(|r| matches!(r, Response::ActivateMana { source, .. } if *source == assistant))
        .expect("its mana ability");
    d.answer(mana);
    while pending(&d.game, |k| matches!(k, DecisionKind::Pay { .. })) {
        let part = legal(&d).into_iter().find(|r| matches!(r, Response::PayPart(_))).expect("a part");
        d.answer(part);
    }
    let v = d.game.view(Audience::Omniscient);
    assert_eq!(v.players[0].library, library - 1);
    assert_eq!(v.players[0].graveyard.len(), 1);
    assert_eq!(d.game.pool(P0)[5], 1, "{{C}}");
}

/// "Then if there are five or more hatchling counters on it, remove all of them and transform
/// it": removing counters as an effect.
/// CR: 122.8, 701.27
#[test]
fn remove_counters_and_transform() {
    let mut d = scenario(
        Spec { battlefield: [vec!["Ludevic's Test Subject"], vec!["Island"; 10]].concat(), ..Spec::default() },
        Spec::default(),
    );
    let egg = d.find(P0, "Ludevic's Test Subject", true);
    for _ in 0..5 {
        d.activate(egg);
        d.pay(vec![]);
        d.pass_until(|g| g.stack_len() == 0);
    }
    let c = d.game.chars(egg).expect("egg");
    assert_eq!(c.name, "Ludevic's Abomination");
    assert_eq!(
        d.game.view(Audience::Omniscient).battlefield.iter().find(|o| o.id == egg).map(|o| o.counters.len()),
        Some(0)
    );
}

/// "When Garruk has two or fewer loyalty counters on him, transform him": a state trigger.
/// CR: 603.8
#[test]
fn state_trigger_transforms() {
    let mut d = scenario(
        Spec { battlefield: vec!["Forest"; 4], hand: vec!["Garruk Relentless"], ..Spec::default() },
        Spec { battlefield: vec!["Runeclaw Bear"], ..Spec::default() },
    );
    d.cast(P0, "Garruk Relentless", &[], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let garruk = d.find(P0, "Garruk Relentless", true);
    let bear = d.find(P1, "Runeclaw Bear", true);
    let fight = legal(&d)
        .into_iter()
        .find(|r| matches!(r, Response::Activate { source, ability: 1, .. } if *source == garruk))
        .expect("the first 0 ability");
    d.answer(fight);
    d.answer(Response::Target(TargetChoice::Object(bear)));
    d.pay(vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let c = d.game.chars(garruk).expect("Garruk");
    assert_eq!(c.name, "Garruk, the Veil-Cursed", "1 loyalty: the state trigger transformed him");
}

/// A modal spell none of whose modes could be chosen (each needs a target there isn't) can't
/// be cast: Ghoulcaller's Chant with an empty graveyard isn't offered; with one Zombie card,
/// only "return target creature card" is possible, and it is.
/// CR: 700.2a, 601.2c
#[test]
fn a_modal_spell_needs_a_mode_it_could_choose() {
    let offered = |graveyard: Vec<&str>| {
        let d = scenario(
            Spec { battlefield: vec!["Swamp"], hand: vec!["Ghoulcaller's Chant"], graveyard, ..Spec::default() },
            Spec::default(),
        );
        let chant = d.find(P0, "Ghoulcaller's Chant", false);
        let mut l = Vec::new();
        d.game.legal(&mut l);
        l.contains(&Response::Cast(chant))
    };
    assert!(!offered(vec![]), "no mode has a target");
    assert!(offered(vec!["Diregraf Ghoul"]), "the first mode has one");
}

/// "Choose one — • Return target creature card … • Return two target Zombie cards …": the
/// targets depend on the mode, chosen first.
/// CR: 700.2a, 601.2c
#[test]
fn targets_depend_on_the_mode() {
    let play = |mode: u32| {
        let mut d = scenario(
            Spec {
                battlefield: vec!["Swamp"],
                hand: vec!["Ghoulcaller's Chant"],
                graveyard: vec!["Runeclaw Bear", "Diregraf Ghoul", "Walking Corpse"],
                ..Spec::default()
            },
            Spec::default(),
        );
        let chant = d.find(P0, "Ghoulcaller's Chant", false);
        d.answer(Response::Cast(chant));
        assert!(pending(&d.game, |k| matches!(k, DecisionKind::ChooseNumber { reason: Reason::Mode, .. })));
        d.answer(Response::Number(mode));
        let mut picked = 0;
        while let DecisionKind::ChooseTarget { among, .. } = d.pending() {
            let pick = among
                .iter()
                .find(|t| matches!(t, TargetChoice::Object(o) if d.game.chars(*o).is_some_and(|c| mode == 1 || c.subtypes.iter().any(|s| s == "zombie"))))
                .copied()
                .expect("a candidate");
            if mode == 1 {
                assert_eq!(among.len(), 3, "any creature card");
            } else {
                assert!(among.iter().all(|t| matches!(t, TargetChoice::Object(o) if d.game.chars(*o).is_some_and(|c| c.subtypes.iter().any(|s| s == "zombie")))), "Zombies only");
            }
            d.answer(Response::Target(pick));
            picked += 1;
            if pending(&d.game, |k| matches!(k, DecisionKind::ChooseTarget { .. }))
                && legal(&d).contains(&Response::Done)
                && picked >= 2
            {
                d.answer(Response::Done);
            }
        }
        d.pay(vec![]);
        d.pass_until(|g| g.stack_len() == 0);
        d.game.view(Audience::Omniscient).players[0].hand.len()
    };
    let hand1 = play(1);
    let hand2 = play(2);
    assert_eq!(hand2, hand1 + 1, "two cards back with the second mode, one with the first");
}

/// "Prevent that damage and remove a +1/+1 counter from it": prevention with an additional
/// effect immediately afterward.
/// CR: 615.5
#[test]
fn prevention_with_an_additional_effect() {
    let mut d = scenario(
        Spec {
            battlefield: [vec!["Swamp"; 3], vec!["Mountain"]].concat(),
            hand: vec!["Unbreathing Horde", "Shock"],
            graveyard: vec!["Diregraf Ghoul", "Walking Corpse"],
            ..Spec::default()
        },
        Spec::default(),
    );
    d.cast(P0, "Unbreathing Horde", &[], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let horde = d.find(P0, "Unbreathing Horde", true);
    assert_eq!(d.game.chars(horde).and_then(|c| c.power), Some(2), "two Zombie cards in the graveyard");
    d.cast(P0, "Shock", &[TargetChoice::Object(horde)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let v = d.game.view(Audience::Omniscient);
    let o = v.battlefield.iter().find(|o| o.id == horde).expect("still there");
    assert_eq!(o.damage, 0, "prevented");
    assert_eq!(d.game.chars(horde).and_then(|c| c.power), Some(1), "one counter removed");
}

/// "Choose a permanent type. Return all cards of the chosen type from your graveyard."
/// CR: 110.4, 608.2d
#[test]
fn choose_a_permanent_type() {
    let mut d = scenario(
        Spec {
            battlefield: vec!["Forest"; 5],
            hand: vec!["Creeping Renaissance"],
            graveyard: vec!["Runeclaw Bear", "Siege Mastodon", "Forest", "Shock"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let before = d.game.view(Audience::Omniscient).players[0].hand.len();
    d.cast(P0, "Creeping Renaissance", &[], vec![]);
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::ChooseNumber { reason: Reason::PermanentType, .. })));
    d.answer(Response::Number(2)); // creature
    d.pass_until(|g| g.stack_len() == 0);
    let v = d.game.view(Audience::Omniscient);
    assert_eq!(v.players[0].hand.len(), before - 1 + 2, "the two creature cards (the spell left the hand)");
    assert_eq!(v.players[0].graveyard.len(), 3, "the Forest, the Shock and the spell itself");
}

/// "As an additional cost, exile X cards from your graveyard. Deals X damage": X announced as
/// it's cast, then the cost exiles that many.
/// CR: 601.2b, 107.3
#[test]
fn exile_x_as_an_additional_cost() {
    let mut d = scenario(
        Spec {
            battlefield: vec!["Mountain"; 2],
            hand: vec!["Harvest Pyre"],
            graveyard: vec!["Shock", "Shock", "Shock"],
            ..Spec::default()
        },
        Spec { battlefield: vec!["Siege Mastodon"], ..Spec::default() },
    );
    let mastodon = d.find(P1, "Siege Mastodon", true);
    let pyre = d.find(P0, "Harvest Pyre", false);
    d.answer(Response::Cast(pyre));
    assert!(pending(&d.game, |k| matches!(k, DecisionKind::ChooseNumber { reason: Reason::ChooseX, max: 3, .. })));
    d.answer(Response::Number(2));
    d.answer(Response::Target(TargetChoice::Object(mastodon)));
    let gy: Vec<Response> =
        d.game.view(Audience::Omniscient).players[0].graveyard.iter().take(2).map(|o| Response::Object(o.id)).collect();
    d.pay(gy);
    d.pass_until(|g| g.stack_len() == 0);
    let v = d.game.view(Audience::Omniscient);
    assert_eq!(v.exile.len(), 2);
    assert_eq!(v.battlefield.iter().find(|o| o.id == mastodon).map(|o| o.damage), Some(2));
}

/// Gutter Grime: the Ooze's ability names the Gutter Grime that made it (a captured
/// referent); its power and toughness follow that Grime's counters.
/// CR: 201.5a, 604.3
#[test]
fn token_ability_names_its_creator() {
    let mut d = scenario(
        Spec {
            battlefield: [vec!["Gutter Grime", "Runeclaw Bear", "Elite Vanguard"], vec!["Mountain"; 2]].concat(),
            hand: vec!["Shock", "Shock"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let bear = d.find(P0, "Runeclaw Bear", true);
    let vanguard = d.find(P0, "Elite Vanguard", true);
    d.cast(P0, "Shock", &[TargetChoice::Object(bear)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let oozes = |d: &tcg_harness::Driver| -> Vec<(Option<i32>, Option<i32>)> {
        d.game
            .view(Audience::Omniscient)
            .battlefield
            .iter()
            .filter_map(|o| d.game.chars(o.id).filter(|c| c.name == "Ooze").map(|c| (c.power, c.toughness)))
            .collect()
    };
    assert_eq!(oozes(&d), vec![(Some(1), Some(1))]);
    d.cast(P0, "Shock", &[TargetChoice::Object(vanguard)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert_eq!(oozes(&d), vec![(Some(2), Some(2)), (Some(2), Some(2))], "both follow the counters");
}

/// "Exile a creature card from your graveyard and pay its mana cost": the mana owed is known
/// once the exile part is paid.
/// CR: 601.2h, 118.8
#[test]
fn pay_the_mana_cost_of_the_exiled_card() {
    let mut d = scenario(
        Spec {
            battlefield: [vec!["Back from the Brink"], vec!["Forest"; 3]].concat(),
            graveyard: vec!["Runeclaw Bear"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let brink = d.find(P0, "Back from the Brink", true);
    let bear_card = d.game.view(Audience::Omniscient).players[0].graveyard[0].id;
    d.activate(brink);
    d.pay(vec![Response::Object(bear_card)]);
    d.pass_until(|g| g.stack_len() == 0);
    let v = d.game.view(Audience::Omniscient);
    assert_eq!(v.exile.len(), 1, "the card is exiled");
    let token = v.battlefield.iter().find(|o| o.token && d.game.chars(o.id).is_some_and(|c| c.name == "Runeclaw Bear"));
    assert!(token.is_some(), "a token copy of it");
    let tapped =
        v.battlefield.iter().filter(|o| o.tapped && d.game.chars(o.id).is_some_and(|c| c.name == "Forest")).count();
    assert_eq!(tapped, 2, "{{1}}{{G}} paid");
}
