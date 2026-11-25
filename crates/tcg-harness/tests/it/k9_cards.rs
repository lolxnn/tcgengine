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

/// "From anywhere" isn't a leaves-the-battlefield ability: what is put into the graveyard together
/// with the source isn't seen by it.
/// CR: 603.6c, 603.10a
#[test]
fn from_anywhere_doesnt_look_back() {
    let src = format!(
        "{ZAP} {}",
        r#"(card "Test Wrath" (cost {0}) (types instant) (spell (destroy (permanents (or creature enchantment)))))"#
    );
    for (spell, exiled) in [("Test Zap", 1), ("Test Wrath", 0)] {
        let mut d = tcg_harness::scenario_with(
            cards(&src),
            Spec { battlefield: vec!["Planar Void"], hand: vec![spell], ..Spec::default() },
            Spec { battlefield: vec!["Test Man"], ..Spec::default() },
        );
        let man = named(&d, "Test Man").unwrap();
        let t = [TargetChoice::Object(man)];
        d.cast(P0, spell, if spell == "Test Zap" { &t } else { &[] }, vec![]);
        settle(&mut d, None);
        // (Zap itself goes to the graveyard too, and is exiled.)
        let n = d.game.view(Audience::Omniscient).exile.len();
        assert_eq!(n, if exiled == 1 { 2 } else { 0 }, "{spell}");
    }
}

/// A permanent knows the zone its spell was cast from.
/// CR: 400.7d, 601.2a
#[test]
fn permanent_cast_from_hand() {
    let src = r#"(card "Test Guest" (cost {0}) (types creature) (pt 1 1)
        (triggered (enters x (and (is this) (cast-from hand))) (gain-life you 2)))"#;
    let mut d =
        tcg_harness::scenario_with(cards(src), Spec { hand: vec!["Test Guest"], ..Spec::default() }, Spec::default());
    d.cast(P0, "Test Guest", &[], vec![]);
    settle(&mut d, None);
    assert_eq!(d.game.life(P0), 22);
}

/// "That player" of "whenever an opponent casts a spell" is the caster, bound by the pattern, also
/// when the spell has left the stack. (Taking control of a spell isn't built: docs/ROADMAP.md.)
/// CR: 601.2i
#[test]
fn caster_is_fixed_as_the_spell_is_cast() {
    let src = r#"(card "Test Study" (cost {0}) (types enchantment)
          (triggered (casts s any :by (opponents) :caster p) (lose-life p 3)))
        (card "Test Seize" (cost {0}) (types instant) (spell (target s (spells any)) (counter s)))
        (card "Test Rest" (cost {0}) (types instant) (spell (gain-life you 1)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { hand: vec!["Test Rest"], ..Spec::default() },
        Spec { battlefield: vec!["Test Study"], hand: vec!["Test Seize"], ..Spec::default() },
    );
    d.answer(Response::Cast(d.find(P0, "Test Rest", false)));
    d.answer(Response::Pass);
    // Its only legal target is the spell (the trigger above it is an ability).
    d.answer(Response::Cast(d.find(P1, "Test Seize", false)));
    settle(&mut d, None);
    assert_eq!(d.game.life(P1), 20);
    assert_eq!(d.game.life(P0), 17, "P0 cast it, and it was countered");
}

/// A token copy of an Aura that would also be a creature can't enchant anything: it isn't created.
/// CR: 303.4d, 303.4g
#[test]
fn a_creature_aura_token_isnt_created() {
    let src = r#"(card "Test Aura" (cost {0}) (types enchantment) (subtypes aura) (enchant creature)
          (triggered (enters x (is this)) (gain-life you 5)))
        (card "Test Image" (cost {0}) (types sorcery)
          (spell (target t (permanents (not creature)))
            (create-token-copy t :count 2 :except ((set-base-pt 3 3) (add-types creature)))))
        (card "Test Copy" (cost {0}) (types sorcery)
          (spell (target t (permanents (not creature))) (create-token-copy t)))"#;
    for (name, tokens) in [("Test Image", 0), ("Test Copy", 1)] {
        let mut d = tcg_harness::scenario_with(
            cards(src),
            Spec { battlefield: vec!["Runeclaw Bear"], hand: vec!["Test Aura", name], ..Spec::default() },
            Spec::default(),
        );
        let bear = d.find(P0, "Runeclaw Bear", true);
        d.cast(P0, "Test Aura", &[TargetChoice::Object(bear)], vec![]);
        settle(&mut d, None);
        let aura = named(&d, "Test Aura").expect("it entered");
        d.cast(P0, name, &[TargetChoice::Object(aura)], vec![]);
        settle(&mut d, None);
        let auras =
            d.game.battlefield().iter().filter(|&&o| d.game.chars(o).is_some_and(|c| c.name == "Test Aura")).count();
        assert_eq!(auras, 1 + tokens, "{name}");
        assert_eq!(d.game.life(P0), 25 + 5 * tokens as i64, "{name}: its enters trigger");
    }
}

/// Madness with Rest in Peace: the player discarding chooses which replacement applies first. Exiled by
/// madness, its owner may cast it; exiled by Rest in Peace, it wasn't "exiled this way".
/// CR: 702.35a, 616.1
#[test]
fn madness_and_another_exile() {
    let src = r#"(card "Test Mad" (cost {9}) (types sorcery) (keyword madness {0}) (spell (gain-life you 7)))
        (card "Test Toss" (cost {0}) (types sorcery) (spell (choose c (cards-in you hand) :by you) (discard c)))"#;
    let mut lives = Vec::new();
    for first in 0..2 {
        let mut d = tcg_harness::scenario_with(
            cards(src),
            Spec { battlefield: vec!["Rest in Peace"], hand: vec!["Test Toss", "Test Mad"], ..Spec::default() },
            Spec::default(),
        );
        d.cast(P0, "Test Toss", &[], vec![]);
        let mut chose = false;
        for _ in 0..40 {
            let mut l = Vec::new();
            d.game.legal(&mut l);
            match d.pending() {
                DecisionKind::Priority if d.game.stack_len() == 0 => break,
                DecisionKind::Priority => d.answer(Response::Pass),
                DecisionKind::ChooseNumber { reason: Reason::Replacement { .. }, .. } => {
                    chose = true;
                    d.answer(Response::Number(first));
                }
                DecisionKind::YesNo { .. } => d.answer(Response::Bool(true)),
                _ => d.answer(l[0].clone()),
            }
        }
        assert!(chose, "two replacements to order");
        lives.push(d.game.life(P0));
    }
    lives.sort();
    assert_eq!(lives, vec![20, 27]);
}

/// A split card given flashback for "its mana cost" costs the mana cost of the half being cast.
/// CR: 709.3a, 702.34a (Past in Flames and Snapcaster Mage rulings)
#[test]
fn granted_flashback_of_a_split_card() {
    let src = r#"(card "Test Flames" (cost {0}) (types sorcery)
          (spell (effect :end-of-turn (affect (cards-in you graveyard (or instant sorcery))
            (add-ability (keyword flashback (mana-cost-of it)))))))"#;
    for (lands, castable) in [(vec!["Mountain"], false), (vec!["Mountain"; 2], true), (vec!["Island"; 2], true)] {
        let mut d = tcg_harness::scenario_with(
            cards(src),
            Spec {
                battlefield: lands.clone(),
                hand: vec!["Test Flames"],
                graveyard: vec!["Fire // Ice"],
                ..Spec::default()
            },
            Spec::default(),
        );
        d.cast(P0, "Test Flames", &[], vec![]);
        settle(&mut d, None);
        let v = d.game.view(Audience::Omniscient);
        let card = v.players[0]
            .graveyard
            .iter()
            .map(|o| o.id)
            .find(|&o| d.game.chars(o).is_some_and(|c| c.name.contains("Fire")))
            .unwrap();
        let mut l = Vec::new();
        d.game.legal(&mut l);
        assert_eq!(l.contains(&Response::Cast(card)), castable, "{lands:?}");
    }
}

/// Syr Konrad: a countered copy of a creature spell isn't a card; a creature card that leaves the
/// graveyard for the battlefield is read as it was in the graveyard, whatever it becomes.
/// CR: 704.5e, 603.10a
#[test]
fn syr_konrad_reads_cards() {
    let src = r#"(card "Test Echo" (cost {0}) (types instant)
          (spell (target s (spells creature)) (as c (copy-spell s)) (counter c)))
        (card "Test Cub" (cost {0}) (types creature) (pt 1 1) (keyword flash))
        (card "Test Stone" (cost {0}) (types enchantment)
          (static (affect (permanents (name "Test Cub")) (set-types enchantment))))
        (card "Test Raise" (cost {0}) (types sorcery)
          (spell (target t (cards-in you graveyard creature)) (move t :to battlefield)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Syr Konrad, the Grim"], hand: vec!["Test Cub", "Test Echo"], ..Spec::default() },
        Spec::default(),
    );
    d.cast(P0, "Test Cub", &[], vec![]);
    let cub = d.game.stack_top().unwrap();
    d.cast(P0, "Test Echo", &[TargetChoice::Object(cub)], vec![]);
    settle(&mut d, None);
    assert_eq!(d.game.life(P1), 20, "a copy of a spell isn't a creature card");

    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Syr Konrad, the Grim", "Test Stone"],
            hand: vec!["Test Raise"],
            graveyard: vec!["Test Cub"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let v = d.game.view(Audience::Omniscient);
    let cub = v.players[0].graveyard[0].id;
    d.cast(P0, "Test Raise", &[TargetChoice::Object(cub)], vec![]);
    settle(&mut d, None);
    assert_eq!(d.game.life(P1), 19, "a creature card left the graveyard, though it entered as no creature");
}

/// An X spell whose target depends on X is offered for every X one mana ability could pay, also one
/// that adds its mana in a loop ("three mana in any combination of colors").
/// CR: 601.2b, 106.4
#[test]
fn mana_potential_counts_a_loop() {
    let src = r#"(card "Test Font" (cost {0}) (types artifact)
          (activated (cost (tap)) (for-each i 3 (add-mana you (one-of W U B R G)))))
        (card "Test Exact" (cost {X}) (types sorcery)
          (spell (target t (permanents (and creature (mana-value = x)))) (destroy t)))"#;
    let d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Test Font", "Runeclaw Bear"], hand: vec!["Test Exact"], ..Spec::default() },
        Spec::default(),
    );
    let mut l = Vec::new();
    d.game.legal(&mut l);
    assert!(l.contains(&Response::Cast(d.find(P0, "Test Exact", false))), "X = 2 for the Bear");
}

/// A search of "your library and/or graveyard": searching only the graveyard finds a card that is
/// there; searching the library too may find nothing.
/// CR: 701.23b
#[test]
fn search_library_and_or_graveyard() {
    let src = r#"(card "Test Both" (cost {0}) (types sorcery)
          (spell (search-library-graveyard c searched you creature) (move c :to battlefield)
            (if searched (shuffle you) (gain-life you 1))))"#;
    for (library, optional) in [(false, false), (true, true)] {
        let mut d = tcg_harness::scenario_with(
            cards(src),
            Spec { hand: vec!["Test Both"], graveyard: vec!["Runeclaw Bear", "Silvercoat Lion"], ..Spec::default() },
            Spec::default(),
        );
        d.answer(Response::Cast(d.find(P0, "Test Both", false)));
        let mut asked = false;
        for _ in 0..20 {
            match d.pending() {
                DecisionKind::Priority if d.game.stack_len() == 0 => break,
                DecisionKind::YesNo { .. } => d.answer(Response::Bool(library)),
                DecisionKind::ChooseObject { can_stop, from, .. } => {
                    assert_eq!(can_stop, optional, "library searched: {library}");
                    asked = true;
                    d.answer(Response::Object(from[0]));
                }
                _ => d.answer(Response::Pass),
            }
        }
        assert!(asked);
        assert_eq!(d.game.life(P0), if library { 21 } else { 20 });
        assert!(named(&d, "Runeclaw Bear").or(named(&d, "Silvercoat Lion")).is_some());
    }
}

/// A search simply for "a card" must find one; one for a quality may find nothing.
/// CR: 701.23b, 701.23d
#[test]
fn search_for_a_card_must_find_one() {
    let src = r#"(card "Test Tutor" (cost {0}) (types sorcery)
          (spell (search-any c you 1) (move c :to hand) (shuffle you)))
        (card "Test Seek" (cost {0}) (types sorcery)
          (spell (search c you library land 1) (move c :to hand) (shuffle you)))"#;
    for (name, optional) in [("Test Tutor", false), ("Test Seek", true)] {
        let mut d =
            tcg_harness::scenario_with(cards(src), Spec { hand: vec![name], ..Spec::default() }, Spec::default());
        d.answer(Response::Cast(d.find(P0, name, false)));
        let mut asked = false;
        for _ in 0..20 {
            match d.pending() {
                DecisionKind::ChooseObject { can_stop, .. } => {
                    assert_eq!(can_stop, optional, "{name}");
                    asked = true;
                    break;
                }
                _ => d.answer(Response::Pass),
            }
        }
        assert!(asked, "{name}: the search asked");
    }
}

/// Evil Twin as a copy of a Clone that copied nothing: the Clone's own copy effect applies in turn.
/// CR: 707.9e, 616.1f
#[test]
fn copy_of_an_uncopied_clone() {
    let src = r#"(card "Test Clone" (cost {0}) (types creature) (pt 0 1)
          (static (replace (enters h (is this)) (as-enters (may :by you
            (choose c (permanents (and creature other)) :by you) (effect :forever (affect this (copy-of c))))))))
        (card "Test Twin" (cost {0}) (types creature) (pt 0 2)
          (static (replace (enters h (is this)) (as-enters (may :by you
            (choose c (permanents (and creature other)) :by you) (effect :forever (affect this (copy-of c))))))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Test Clone", "Grizzly Bears"], hand: vec!["Test Twin"], ..Spec::default() },
        Spec::default(),
    );
    let (clone, bears) = (d.find(P0, "Test Clone", true), d.find(P0, "Grizzly Bears", true));
    d.answer(Response::Cast(d.find(P0, "Test Twin", false)));
    let mut picks = vec![bears, clone];
    for _ in 0..40 {
        let mut l = Vec::new();
        d.game.legal(&mut l);
        match d.pending() {
            DecisionKind::Priority if d.game.stack_len() == 0 => break,
            DecisionKind::Priority => d.answer(Response::Pass),
            DecisionKind::YesNo { .. } => d.answer(Response::Bool(true)),
            DecisionKind::ChooseObject { .. } => d.answer(Response::Object(picks.pop().unwrap())),
            _ => d.answer(l[0].clone()),
        }
    }
    let n = d.game.battlefield().iter().filter(|&&o| d.game.chars(o).is_some_and(|c| c.name == "Grizzly Bears"));
    assert_eq!(n.count(), 2);
}

/// Play "Test Ego" (copies a chosen creature or planeswalker with two more counters) over a
/// battlefield, choosing in order; the entered permanent's name and counters.
fn ego(battlefield: Vec<&'static str>, picks: &[&str]) -> (String, u32, u32) {
    let src = r#"(card "Test Clone" (cost {0}) (types creature) (pt 0 1)
          (static (replace (enters h (is this)) (as-enters (may :by you
            (choose c (permanents (and (or creature planeswalker) other)) :by you)
            (effect :forever (affect this (copy-of c))))))))
        (card "Test Walker" (cost {0}) (types planeswalker) (subtypes jace) (loyalty 3)
          (loyalty-ability +1 (gain-life you 1)))
        (card "Test Ego" (cost {0}) (types creature) (pt 0 0)
          (static (replace (enters h (is this)) (as-enters (may :by you
            (choose c (permanents (and (or creature planeswalker) other)) :by you)
            (effect :forever (affect this (copy-of c)
              (copy-enters-with +1/+1 2 :if creature) (copy-enters-with loyalty 2 :if planeswalker))))))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield, hand: vec!["Test Ego"], ..Spec::default() },
        Spec::default(),
    );
    let before = d.game.battlefield().to_vec();
    let mut picks: Vec<_> = picks.iter().rev().map(|n| d.find(P0, n, true)).collect();
    d.answer(Response::Cast(d.find(P0, "Test Ego", false)));
    for _ in 0..40 {
        let mut l = Vec::new();
        d.game.legal(&mut l);
        match d.pending() {
            DecisionKind::Priority if d.game.stack_len() == 0 => break,
            DecisionKind::Priority => d.answer(Response::Pass),
            DecisionKind::YesNo { .. } => d.answer(Response::Bool(true)),
            DecisionKind::ChooseObject { .. } => d.answer(Response::Object(picks.pop().unwrap())),
            _ => d.answer(l[0].clone()),
        }
    }
    let new = *d.game.battlefield().iter().find(|o| !before.contains(o)).expect("it entered");
    let name = d.game.chars(new).unwrap().name.to_string();
    let v = d.game.view(tcg_kernel::Audience::Omniscient);
    let o = v.battlefield.iter().find(|o| o.id == new).unwrap();
    let n = |kind: &str| o.counters.iter().filter(|(k, _)| k == kind).map(|(_, n)| *n).sum();
    (name, n("+1/+1"), n("loyalty"))
}

/// A copy's additional counters, by what the copy is; a copied planeswalker's own loyalty too.
/// CR: 707.9e, 707.9f, 306.5b
#[test]
fn copy_enters_with_counters() {
    assert_eq!(ego(vec!["Grizzly Bears"], &["Grizzly Bears"]), ("Grizzly Bears".into(), 2, 0));
    assert_eq!(ego(vec!["Test Walker"], &["Test Walker"]), ("Test Walker".into(), 0, 5));
}

/// Altered Ego's example: as a copy of a Clone that then copies something else, no counters.
/// CR: 707.9e
#[test]
fn later_copy_effect_drops_additional_effect() {
    let got = ego(vec!["Test Clone", "Grizzly Bears"], &["Test Clone", "Grizzly Bears"]);
    assert_eq!(got, ("Grizzly Bears".into(), 0, 0));
}
