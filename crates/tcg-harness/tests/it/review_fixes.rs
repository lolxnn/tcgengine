//! Engine fixes found by a batch's review that a card scenario can't state: what a player sees of a card
//! exiled face down, and a printed keyword with a computed argument.

use tcg_harness::{Driver, P0, P1, Spec, scenario_with_n};
use tcg_kernel::*;

fn compile(src: &str) -> Result<Vec<tcg_ir::CardDef>, String> {
    let prelude = tcg_lang::load_prelude(&std::fs::read_to_string("../../cards/prelude.card").unwrap()).unwrap();
    tcg_lang::compile_source(src, &prelude)
        .map_err(|errors| errors.iter().map(|e| e.message.as_str()).collect::<Vec<_>>().join("\n"))
}

fn settle(d: &mut Driver) {
    for _ in 0..500 {
        match d.pending() {
            DecisionKind::Priority if d.game.stack_len() == 0 => return,
            DecisionKind::Priority => d.answer(Response::Pass),
            DecisionKind::ManaAbilities => d.answer(Response::Done),
            _ => {
                let mut l = Vec::new();
                d.game.legal(&mut l);
                d.answer(l[0].clone());
            }
        }
    }
    panic!("never settled: {:?}", d.game.pending());
}

/// The cards named in the moves from a library that `a` sees (`None`: a card it isn't told).
fn library_moves(d: &Driver, a: Audience) -> Vec<Option<String>> {
    d.game
        .events(a)
        .iter()
        .filter_map(|e| match e {
            Event::Move { card, from: Zone::Library, to: Zone::Exile, .. } => {
                Some(card.map(|c| d.game.db().get(c).unwrap().name.clone()))
            }
            _ => None,
        })
        .collect()
}

const EXILES: &str = r#"
(card "Test Bear" (cost {0}) (types creature) (subtypes bear) (pt 2 2))
(card "Test Open" (cost {0}) (types sorcery) (spell (exile (top-of-library you 1))))
(card "Test Hidden" (cost {0}) (types sorcery) (spell (exile-linked (top-of-library you 1) :face-down)))
"#;

fn exiles(spell: &str) -> Driver {
    let mut d = scenario_with_n(
        compile(EXILES).unwrap(),
        vec![Spec { hand: vec![spell], library: Some(vec!["Test Bear"; 20]), ..Spec::default() }, Spec::default()],
        Options::default(),
    );
    let hand = d.game.view(Audience::Omniscient).players[0].hand.clone();
    let is_it = |o: &&ObjectView| o.card.is_some_and(|c| d.game.db().get(c).unwrap().name == spell);
    let o = hand.iter().find(is_it).expect("in hand").id;
    d.answer(Response::Cast(o));
    settle(&mut d);
    d
}

/// A card exiled face down from a library isn't named to the players who can't look at it, in the log either.
/// CR: 406.3
#[test]
fn a_card_exiled_face_down_isnt_named() {
    let d = exiles("Test Hidden");
    assert_eq!(library_moves(&d, Audience::Player(P1)), [None]);
    assert_eq!(library_moves(&d, Audience::Spectator), [None]);
    assert_eq!(library_moves(&d, Audience::Omniscient), [Some("Test Bear".to_string())]);
}

/// Exiled face up, everyone sees it.
/// CR: 406.3
#[test]
fn a_card_exiled_face_up_is_named() {
    let d = exiles("Test Open");
    for a in [Audience::Player(P0), Audience::Player(P1), Audience::Spectator] {
        assert_eq!(library_moves(&d, a), [Some("Test Bear".to_string())]);
    }
}

/// A printed keyword's argument is read as a constant: a computed one is refused, not read as nothing. Granted
/// by an effect, it is computed then.
#[test]
fn a_printed_keywords_computed_argument_is_refused() {
    let card = |ability: &str| format!(r#"(card "Test Bender" (cost {{0}}) (types creature) (pt 1 2) {ability})"#);
    for computed in ["(power this)", "(count (permanents creature))", "(+ 1 (counters this charge))"] {
        let why = compile(&card(&format!("(keyword firebending {computed})"))).expect_err("refused");
        assert!(why.contains("constant"), "{why}");
    }
    for constant in ["firebending 2", "ward {2}", "ward (cost (pay-life 2))", "annihilator 2"] {
        compile(&card(&format!("(keyword {constant})"))).unwrap();
    }
    compile(&card("(static (affect this (add-ability (keyword firebending (power it)))))")).unwrap();
}
