//! Cards found wrong by the blind conversions of 2026-11-24 (docs/reports): each scenario failed, or
//! was judged wrong by the rule, before its card was corrected.

use tcg_harness::{Driver, P0, P1, Spec};
use tcg_kernel::*;

fn cards(src: &str) -> Vec<tcg_ir::CardDef> {
    let prelude = tcg_lang::load_prelude(&std::fs::read_to_string("../../cards/prelude.card").unwrap()).unwrap();
    tcg_lang::compile_source(src, &prelude).unwrap()
}

fn named(d: &Driver, name: &str) -> Option<ObjectId> {
    d.game.battlefield().iter().copied().find(|&o| d.game.chars(o).is_some_and(|c| c.name == name))
}

/// Pass until the stack is empty at a priority, choosing `pick` when it is offered, saying yes, and
/// otherwise the first legal answer.
fn settle(d: &mut Driver, pick: Option<ObjectId>) {
    for _ in 0..60 {
        let mut l = Vec::new();
        d.game.legal(&mut l);
        let r = match d.game.pending().map(|p| p.kind.clone()) {
            None => return,
            Some(DecisionKind::Priority) if d.game.stack_len() == 0 => return,
            Some(DecisionKind::Priority) => Response::Pass,
            Some(DecisionKind::YesNo { .. }) => Response::Bool(true),
            _ => pick
                .and_then(|o| {
                    [Response::Object(o), Response::Target(TargetChoice::Object(o))].into_iter().find(|r| l.contains(r))
                })
                .or_else(|| l.iter().find(|r| **r == Response::Done).cloned().filter(|_| l.len() == 1))
                .unwrap_or_else(|| l[0].clone()),
        };
        d.answer(r);
    }
}

const ZAP: &str = r#"(card "Test Zap" (cost {0}) (types instant) (spell (target t (permanents creature)) (destroy t)))
  (card "Test Man" (cost {0}) (types creature) (subtypes human) (pt 2 3))"#;

/// Death's Caress: a destroyed Human is judged as it last existed.
/// CR: 608.2h
#[test]
fn deaths_caress() {
    let mut d = tcg_harness::scenario_with(
        cards(ZAP),
        Spec { battlefield: vec!["Swamp"; 5], hand: vec!["Death's Caress"], ..Spec::default() },
        Spec { battlefield: vec!["Test Man"], ..Spec::default() },
    );
    let man = named(&d, "Test Man").unwrap();
    d.cast(P0, "Death's Caress", &[TargetChoice::Object(man)], vec![]);
    settle(&mut d, None);
    assert_eq!(d.game.life(P0), 23);
}

/// Psychic Miasma: a discarded land returns it to its owner's hand.
/// CR: 400.7j
#[test]
fn psychic_miasma() {
    for (card, back) in [("Plains", true), ("Grizzly Bears", false)] {
        let mut d = tcg_harness::scenario_with(
            vec![],
            Spec { battlefield: vec!["Swamp"; 2], hand: vec!["Psychic Miasma"], ..Spec::default() },
            Spec { hand: vec!["Grizzly Bears"], ..Spec::default() },
        );
        let chosen = d.find(P1, card, false);
        d.cast(P0, "Psychic Miasma", &[TargetChoice::Player(P1)], vec![]);
        settle(&mut d, Some(chosen));
        let hand = &d.game.view(Audience::Omniscient).players[0].hand;
        let is = |o: &&ObjectView| o.card.and_then(|c| d.game.db().get(c)).is_some_and(|c| c.name == "Psychic Miasma");
        assert_eq!(hand.iter().filter(is).count() == 1, back, "{card}");
    }
}

/// Troublemaker Ouphe: "if it was bargained" looks back once the Ouphe has left.
/// CR: 603.4, 608.2h
#[test]
fn bargained_and_gone() {
    let src = format!(
        "{ZAP} {}",
        r#"(card "Test Trinket" (cost {0}) (types artifact)) (card "Test Idol" (cost {0}) (types artifact))"#
    );
    let mut d = tcg_harness::scenario_with(
        cards(&src),
        Spec {
            battlefield: vec!["Forest", "Forest", "Test Trinket"],
            hand: vec!["Troublemaker Ouphe", "Test Zap"],
            ..Spec::default()
        },
        Spec { battlefield: vec!["Test Idol"], ..Spec::default() },
    );
    let [trinket, idol] = ["Test Trinket", "Test Idol"].map(|n| named(&d, n).unwrap());
    let o = d.find(P0, "Troublemaker Ouphe", false);
    d.answer(Response::Cast(o));
    for _ in 0..30 {
        let mut l = Vec::new();
        d.game.legal(&mut l);
        match d.pending() {
            DecisionKind::ChooseNumber { .. } => d.answer(Response::Number(1)),
            DecisionKind::ChooseTarget { .. } => d.answer(Response::Target(TargetChoice::Object(idol))),
            DecisionKind::Priority if named(&d, "Troublemaker Ouphe").is_some() && d.game.stack_len() == 1 => break,
            DecisionKind::Priority => d.answer(Response::Pass),
            _ if l.contains(&Response::Object(trinket)) => d.answer(Response::Object(trinket)),
            _ => d.pay(vec![Response::Object(trinket)]),
        }
    }
    let ouphe = named(&d, "Troublemaker Ouphe").expect("it entered");
    d.cast(P0, "Test Zap", &[TargetChoice::Object(ouphe)], vec![]);
    settle(&mut d, None);
    assert!(named(&d, "Test Idol").is_none(), "exiled though the Ouphe left");
}

/// Pillar of Flame: a creature whose damage was prevented isn't exiled; one dealt damage is.
/// CR: 614.1a, 615.1
#[test]
fn pillar_of_flame() {
    let src = format!(
        "{ZAP} {}",
        r#"(card "Test Ward" (cost {0}) (types instant)
             (spell (target t (permanents creature)) (effect :end-of-turn (prevent (dealt-damage :to-object (o (is t)))))))"#
    );
    for ward in [false, true] {
        let mut d = tcg_harness::scenario_with(
            cards(&src),
            Spec {
                battlefield: vec!["Mountain"],
                hand: vec!["Pillar of Flame", "Test Ward", "Test Zap"],
                ..Spec::default()
            },
            Spec { battlefield: vec!["Test Man"], ..Spec::default() },
        );
        let man = named(&d, "Test Man").unwrap();
        if ward {
            d.cast(P0, "Test Ward", &[TargetChoice::Object(man)], vec![]);
            settle(&mut d, None);
        }
        d.cast(P0, "Pillar of Flame", &[TargetChoice::Object(man)], vec![]);
        settle(&mut d, None);
        d.cast(P0, "Test Zap", &[TargetChoice::Object(man)], vec![]);
        settle(&mut d, None);
        assert_eq!(d.game.view(Audience::Omniscient).exile.len(), usize::from(!ward), "{ward}");
    }
}

/// Undead Alchemist exiles the milled creature card and makes a Zombie.
/// CR: 400.7, 603.6
#[test]
fn undead_alchemist() {
    let src = r#"(card "Test Mill" (cost {0}) (types instant) (spell (target p (players)) (mill p 1)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Undead Alchemist"], hand: vec!["Test Mill"], ..Spec::default() },
        Spec { library: Some(vec!["Grizzly Bears"; 30]), ..Spec::default() },
    );
    d.cast(P0, "Test Mill", &[TargetChoice::Player(P1)], vec![]);
    settle(&mut d, None);
    assert_eq!(d.game.view(Audience::Omniscient).exile.len(), 1);
    assert!(named(&d, "Zombie").is_some());
}

/// `as` over a `together` of moves and draws binds both, though the draws are a batch of their own.
/// CR: 121.2, 608.2c
#[test]
fn as_binds_moves_and_draws() {
    let src = r#"(card "Test Swap" (cost {0}) (types sorcery)
        (spell (as r (together (exile (cards-in you hand)) (draw you 3))) (gain-life you (count r))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { hand: vec!["Test Swap", "Grizzly Bears", "Plains"], ..Spec::default() },
        Spec::default(),
    );
    let before = d.game.view(Audience::Omniscient).players[0].hand.len() - 1;
    d.cast(P0, "Test Swap", &[], vec![]);
    settle(&mut d, None);
    assert_eq!(d.game.view(Audience::Omniscient).exile.len(), before);
    assert_eq!(d.game.life(P0), 20 + before as i64 + 3);
}

/// Library of Leng: only a discard an effect causes may go to the library, not one paid as a cost.
/// CR: 614.6, 701.9a
#[test]
fn library_of_leng() {
    let src = r#"(card "Test Pitch" (cost {0}) (types instant)
          (spell (choose c (cards-in you hand creature) :by you) (discard c)))
        (card "Test Toll" (cost {0}) (types instant)
          (additional-cost (cost (discard x (cards-in you hand creature))))
          (spell (gain-life you 1)))"#;
    for (name, graveyard) in [("Test Pitch", 1), ("Test Toll", 2)] {
        let mut d = tcg_harness::scenario_with(
            cards(src),
            Spec { battlefield: vec!["Library of Leng"], hand: vec![name, "Grizzly Bears"], ..Spec::default() },
            Spec::default(),
        );
        let (bear, spell) = (d.find(P0, "Grizzly Bears", false), d.find(P0, name, false));
        d.answer(Response::Cast(spell));
        settle(&mut d, Some(bear));
        assert_eq!(d.game.view(Audience::Omniscient).players[0].graveyard.len(), graveyard, "{name}");
    }
}
