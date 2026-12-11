//! "You may cast this card … by [cost] in addition to paying its other costs" (118.8, 601.2f): jump-start, the
//! `:additional` of a casting permission, and "whenever it deals damage" once for each source.

use tcg_harness::{Driver, P0, P1, Spec, scenario_with_n};
use tcg_kernel::*;

fn compile(src: &str) -> Result<Vec<tcg_ir::CardDef>, String> {
    let prelude = tcg_lang::load_prelude(&std::fs::read_to_string("../../cards/prelude.card").unwrap()).unwrap();
    tcg_lang::compile_source(src, &prelude)
        .map_err(|errors| errors.iter().map(|e| e.message.as_str()).collect::<Vec<_>>().join("\n"))
}

const CARDS: &str = r#"
(card "Test Bear" (cost {0}) (types creature) (subtypes bear) (pt 2 2))
(card "Test Wall" (cost {0}) (types creature) (pt 0 2))
(card "Test Rock" (cost {0}) (types artifact) (activated (cost (tap)) (add-mana you {C})))

(card "Test Jump" (cost {1}) (types sorcery) (keyword jump-start) (spell (gain-life you 7)))
(card "Test Silence" (cost {0}) (types enchantment)
  (triggered (casts s sorcery :by you) (counter s)))
(card "Test Bargain" (cost {0}) (types enchantment)
  (static (affect you (alternative-cost sorcery (cost (pay-life 3)) :as life))))

(card "Test Phoenix" (cost {1}) (types creature) (pt 1 1)
  (static :zone graveyard (affect this (may-cast :from graveyard :additional (cost (pay-life 2)) :as reborn)))
  (static (replace (enters _ (is this)) :if (holds this (cast-via reborn)) (modify (with-counters +1/+1 1)))))
(card "Test Memory" (cost {0}) (types enchantment)
  (static (affect (cards-in you graveyard creature) (may-cast :from graveyard))))

(card "Test Story" (cost {9}) (types creature) (pt 3 3) (keyword retrace)
  (adventure "Test Tale" (cost {1}) (types sorcery) (subtypes adventure) (spell (gain-life you 4))))

(card "Test Pact" (cost {0}) (types enchantment)
  (static (affect you (cast-from-top (or creature sorcery) :additional (cost (sacrifice _ (permanents (and artifact (controlled-by you)))))))))
(card "Test Morph" (cost {9}) (types creature) (pt 5 5) (keyword morph {9}))

(card "Test Fang" (cost {0}) (types creature) (pt 5 5) (keyword trample)
  (triggered (one-or-more (dealt-damage :source (s (and creature (controlled-by you))) :combat) :each-object :total n)
    (gain-life you (* 100 n)) (put-counters s charge 1)))
"#;

fn view(d: &Driver) -> View {
    d.game.view(Audience::Omniscient)
}

fn legal(d: &Driver) -> Vec<Response> {
    let mut out = Vec::new();
    d.game.legal(&mut out);
    out
}

fn name_of(d: &Driver, o: &ObjectView) -> String {
    o.card.and_then(|c| d.game.db().get(c)).map(|c| c.name.clone()).unwrap_or_default()
}

/// Go on until P0's priority with an empty stack: `number` to a choice of a number (the way to cast it), else the
/// first legal answer, taking mana while it is offered.
fn settle_with(d: &mut Driver, number: u32) {
    for _ in 0..500 {
        match d.pending() {
            DecisionKind::Priority if d.game.stack_len() == 0 => return,
            DecisionKind::Priority => d.answer(Response::Pass),
            DecisionKind::ChooseNumber { min, max, .. } => d.answer(Response::Number(number.clamp(min, max))),
            _ => {
                let l = legal(d);
                d.answer(l[0].clone());
            }
        }
    }
    panic!("never settled: {:?}", d.game.pending());
}

/// P0's permanents, hand, graveyard and library (the last on top). Two players, so that P0 doesn't draw on the
/// first turn (103.8a) and the hand and the top card are those given.
fn game(
    battlefield: Vec<&'static str>,
    hand: Vec<&'static str>,
    graveyard: Vec<&'static str>,
    library: Vec<&'static str>,
) -> Driver {
    let p0 = Spec { hand, battlefield, graveyard, library: Some(library), ..Spec::default() };
    scenario_with_n(
        compile(CARDS).unwrap(),
        vec![p0, Spec::default()],
        Options { scenario: true, ..Options::default() },
    )
}

fn in_graveyard(battlefield: Vec<&'static str>, hand: Vec<&'static str>, card: &'static str) -> (Driver, ObjectId) {
    let d = game(battlefield, hand, vec![card], vec!["Test Wall"; 30]);
    let o = view(&d).players[0].graveyard[0].id;
    (d, o)
}

fn graveyard(d: &Driver) -> Vec<String> {
    view(d).players[0].graveyard.iter().map(|o| name_of(d, o)).collect()
}

fn exiled(d: &Driver) -> Vec<String> {
    view(d).exile.iter().map(|o| name_of(d, o)).collect()
}

fn life(d: &Driver) -> i64 {
    view(d).players[0].life
}

/// Any card is discarded, and the spell is exiled as it resolves, or is countered.
/// CR: 702.133a
#[test]
fn jump_start_discards_a_card_and_exiles() {
    for (extra, gained) in [(None, 7), (Some("Test Silence"), 0)] {
        let field = ["Test Rock"].into_iter().chain(extra).collect();
        let (mut d, o) = in_graveyard(field, vec!["Test Bear"], "Test Jump");
        d.answer(Response::Cast(o));
        settle_with(&mut d, 0);
        assert_eq!(life(&d), 20 + gained);
        assert_eq!((graveyard(&d), exiled(&d)), (vec!["Test Bear".into()], vec!["Test Jump".into()]));
    }
}

/// With no card to discard, or no mana, it can't be cast; from the hand nothing is discarded or exiled.
/// CR: 702.133a, 601.2h
#[test]
fn jump_start_needs_its_costs() {
    let (d, o) = in_graveyard(vec!["Test Rock"], vec![], "Test Jump");
    assert!(!legal(&d).contains(&Response::Cast(o)), "no card");
    let (d, o) = in_graveyard(vec![], vec!["Test Bear"], "Test Jump");
    assert!(!legal(&d).contains(&Response::Cast(o)), "no mana");
    let mut d = game(vec!["Test Rock"], vec!["Test Jump", "Test Bear"], vec![], vec!["Test Wall"; 30]);
    let o = d.find(P0, "Test Jump", false);
    d.answer(Response::Cast(o));
    settle_with(&mut d, 0);
    assert_eq!((life(&d), graveyard(&d), exiled(&d).len()), (27, vec!["Test Jump".into()], 0));
}

/// An alternative cost replaces the mana cost, not the additional cost.
/// CR: 118.9d, 601.2f
#[test]
fn an_alternative_cost_still_needs_the_additional_one() {
    let (mut d, o) = in_graveyard(vec!["Test Bargain"], vec!["Test Bear"], "Test Jump");
    d.answer(Response::Cast(o));
    settle_with(&mut d, 0);
    assert_eq!((life(&d), graveyard(&d), exiled(&d)), (24, vec!["Test Bear".into()], vec!["Test Jump".into()]));
    let (d, o) = in_graveyard(vec!["Test Bargain"], vec![], "Test Jump");
    assert!(!legal(&d).contains(&Response::Cast(o)));
}

/// A named permission is known of the permanent; another effect's permission is used without the cost.
/// CR: 118.8, 601.3
#[test]
fn the_cost_belongs_to_the_permission() {
    let (mut d, o) = in_graveyard(vec!["Test Rock"], vec![], "Test Phoenix");
    d.answer(Response::Cast(o));
    settle_with(&mut d, 0);
    let counters = |d: &Driver| view(d).battlefield.iter().any(|o| !o.counters.is_empty());
    assert_eq!((life(&d), counters(&d)), (18, true));
    let mut seen = Vec::new();
    for way in 0..2 {
        let (mut d, o) = in_graveyard(vec!["Test Rock", "Test Memory"], vec![], "Test Phoenix");
        d.answer(Response::Cast(o));
        settle_with(&mut d, way);
        seen.push((life(&d), counters(&d)));
    }
    seen.sort_unstable();
    assert_eq!(seen, [(18, true), (20, false)]);
}

/// "This card" is every face it could be cast as.
/// CR: 702.81a, 716.3
#[test]
fn retrace_covers_the_adventure() {
    let (mut d, o) = in_graveyard(vec!["Test Rock"], vec!["Plains"], "Test Story");
    d.answer(Response::Cast(o));
    settle_with(&mut d, 0);
    assert_eq!((life(&d), graveyard(&d), exiled(&d)), (24, vec!["Plains".into()], vec!["Test Story".into()]));
}

/// From the top of the library: the cost is paid as well, also by a card cast face down; without it, the card
/// isn't offered, nor is one the permission doesn't cover.
/// CR: 601.2f, 601.3e, 702.37c
#[test]
fn from_the_top_with_an_additional_cost() {
    let top = |field: Vec<&'static str>, card| {
        let library = vec!["Test Wall"; 29].into_iter().chain([card]).collect();
        let d = game(field, vec![], vec![], library);
        let o = legal(&d).into_iter().find(|r| matches!(r, Response::Cast(_)));
        (d, o)
    };
    let (mut d, o) = top(vec!["Test Pact", "Test Rock", "Test Rock"], "Test Jump");
    d.answer(o.unwrap());
    settle_with(&mut d, 0);
    assert_eq!((life(&d), graveyard(&d).len()), (27, 2), "the spell and the artifact sacrificed");
    let (mut d, o) = top(vec!["Test Pact", "Test Rock", "Test Rock", "Test Rock"], "Test Morph");
    d.answer(o.unwrap());
    settle_with(&mut d, 0);
    assert!(view(&d).battlefield.iter().any(|o| o.power == Some(2)) && graveyard(&d) == ["Test Rock"]);
    assert!(top(vec!["Test Pact"], "Test Bear").1.is_none(), "no artifact");
    assert!(top(vec!["Test Pact", "Test Rock"], "Test Rock").1.is_none(), "an artifact spell");
}

/// One trigger for each creature that dealt damage, with all it dealt at once.
/// CR: 603.2c, 510.2
#[test]
fn damage_triggers_once_for_each_source() {
    let p0 = Spec { battlefield: vec!["Test Fang", "Test Bear"], ..Spec::default() };
    let p1 = Spec { battlefield: vec!["Test Wall"], ..Spec::default() };
    let mut d = scenario_with_n(
        compile(CARDS).unwrap(),
        vec![p0, p1, Spec::default()],
        Options { scenario: true, ..Options::default() },
    );
    let declaring = |g: &Game, k| g.pending().is_some_and(|p| p.kind == DecisionKind::Declare(k));
    d.pass_until(|g| g.active_player() == P0 && declaring(g, DeclareKind::Attackers));
    let (fang, bear, wall) =
        (d.find(P0, "Test Fang", true), d.find(P0, "Test Bear", true), d.find(P1, "Test Wall", true));
    for attacker in [fang, bear] {
        d.answer(Response::Attack { attacker, defender: P1 });
    }
    if legal(&d).contains(&Response::Done) {
        d.answer(Response::Done);
    }
    d.pass_until(|g| declaring(g, DeclareKind::Blockers));
    d.answer(Response::Block { blocker: wall, attacker: fang });
    d.pass_until(|g| matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::ChooseNumber { .. })));
    d.answer(Response::Number(2));
    d.pass_until(|g| g.active_player() == P1);
    let v = view(&d);
    // 2 to the wall and 3 trampled over, 2 by the other attacker: two triggers, 700 in all.
    assert_eq!((v.players[0].life, v.players[1].life), (720, 15));
    let charges = |id| v.battlefield.iter().find(|o| o.id == id).map(|o| o.counters.iter().map(|c| c.1).sum::<u32>());
    assert_eq!((charges(fang), charges(bear)), (Some(1), Some(1)));
}

/// `:each-object` still needs something to key on.
#[test]
fn each_object_needs_an_object_or_a_source() {
    let e = compile(
        r#"(card "T" (cost {0}) (types enchantment)
             (triggered (one-or-more (dealt-damage :combat) :each-object :total n) (gain-life you n)))"#,
    )
    .unwrap_err();
    assert!(e.contains(":each-object needs a pattern"), "{e}");
}
