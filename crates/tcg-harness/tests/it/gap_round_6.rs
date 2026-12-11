//! Gap round 6 (phase 2): what a resolving effect says a permanent "is" or "has" is true as it enters
//! (611.2e: `move … :is (MOD…)`), and cards put onto the battlefield face down with the characteristics the
//! effect lists (708.2, 708.3).

use tcg_harness::{Driver, P0, Spec, scenario_with_n};
use tcg_kernel::*;

fn compile(src: &str) -> Result<Vec<tcg_ir::CardDef>, String> {
    let prelude = tcg_lang::load_prelude(&std::fs::read_to_string("../../cards/prelude.card").unwrap()).unwrap();
    tcg_lang::compile_source(src, &prelude)
        .map_err(|errors| errors.iter().map(|e| e.message.as_str()).collect::<Vec<_>>().join("\n"))
}

/// Creatures, what looks at them entering, and spells that put them there. `Test Tell KIND` gains 1 life
/// for each such permanent, 100 for each such creature card in a graveyard.
const CARDS: &str = r#"
(card "Test Bear" (cost {0}) (types creature) (subtypes bear) (pt 2 2)
  (triggered (enters _ (is this)) (gain-life you 1000)))
(card "Test Morph" (cost {0}) (types creature) (subtypes elf) (pt 5 5) (keyword morph {0}))

(card "Test Zombie Watcher" (cost {0}) (types enchantment)
  (triggered (enters _ (subtype zombie)) (gain-life you 10)))
(card "Test Zombie Lord" (cost {0}) (types enchantment)
  (static (replace (enters _ (subtype zombie)) (modify (with-counters +1/+1 3)))))
(card "Test Grave Watcher" (cost {0}) (types enchantment)
  (triggered (moves _ (subtype zombie) :from graveyard) (gain-life you 10)))
(card "Test Cage" (cost {0}) (types artifact)
  (static (forbid (enters _ creature :from graveyard))))
(card "Test Priest" (cost {0}) (types enchantment)
  (static (replace (enters x (and creature (not token))) (instead (exile x)))))

(card "Test Raise Is" (cost {0}) (types sorcery)
  (spell (move (cards-in you graveyard creature) :to battlefield
    :is ((add-colors black) (add-subtypes zombie)))))
(card "Test Raise Becomes" (cost {0}) (types sorcery)
  (spell (as r (move (cards-in you graveyard creature) :to battlefield))
    (effect :forever (affect r (add-colors black) (add-subtypes zombie)))))
(card "Test Raise Plain" (cost {0}) (types sorcery)
  (spell (move (cards-in you graveyard creature) :to battlefield)))
(card "Test Raise Exile" (cost {0}) (types sorcery)
  (spell (move (objects exile creature) :to battlefield)))
(card "Test Raise Small" (cost {0}) (types sorcery)
  (spell (move (cards-in you graveyard creature) :to battlefield
    :is ((add-subtypes spirit) (set-base-pt 1 1) (add-ability (keyword flying))))))
(card "Test Down" (cost {0}) (types sorcery)
  (spell (move (cards-in you graveyard creature) :to battlefield :face-down)))
(card "Test Down Cyber" (cost {0}) (types sorcery)
  (spell (move (cards-in you graveyard creature) :to battlefield :face-down
    :is ((set-types artifact creature) (set-subtypes zombie) (set-base-pt 4 3)))))
(card "Test Down Exile" (cost {0}) (types sorcery)
  (spell (move (objects exile creature) :to battlefield :face-down
    :is ((set-types artifact creature) (set-subtypes zombie) (set-base-pt 4 3)))))
(card "Test Down Forest" (cost {0}) (types sorcery)
  (spell (move (cards-in you graveyard creature) :to battlefield :face-down
    :is ((set-types land) (set-subtypes forest)))))

(card "Test Entomb" (cost {0}) (types sorcery) (spell (exile (cards-in you graveyard creature))))
(card "Test Shatter" (cost {0}) (types sorcery) (spell (destroy (permanents artifact))))
(card "Test Blink" (cost {0}) (types sorcery)
  (spell (as e (exile (permanents creature))) (move e :to battlefield)))
(card "Test Copy" (cost {0}) (types sorcery) (spell (for-each c (permanents creature) (create-token-copy c))))

(card "Test Tell Zombie" (cost {0}) (types sorcery)
  (spell (gain-life you (+ (count (permanents (subtype zombie)))
    (* 100 (count (cards-in you graveyard (subtype zombie))))))))
(card "Test Tell Black" (cost {0}) (types sorcery) (spell (gain-life you (count (permanents (color black))))))
(card "Test Tell Artifact" (cost {0}) (types sorcery)
  (spell (gain-life you (count (permanents (and artifact creature (subtype zombie)))))))
(card "Test Tell Named" (cost {0}) (types sorcery)
  (spell (gain-life you (count (permanents (subtype bear))))))
(card "Test Tell Flying" (cost {0}) (types sorcery)
  (spell (gain-life you (count (permanents (and (has flying) (subtype bear) (subtype spirit)))))))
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

fn settle(d: &mut Driver) {
    for _ in 0..500 {
        match d.pending() {
            DecisionKind::Priority if d.game.stack_len() == 0 => return,
            DecisionKind::Priority => d.answer(Response::Pass),
            DecisionKind::ManaAbilities => d.answer(Response::Done),
            _ => {
                let l = legal(d);
                d.answer(l[0].clone());
            }
        }
    }
    panic!("never settled: {:?}", d.game.pending());
}

/// A three-player game with these permanents and creature cards in P0's graveyard, who holds the spells.
fn game(battlefield: Vec<&'static str>, graveyard: Vec<&'static str>, hand: Vec<&'static str>) -> Driver {
    let p0 = Spec { hand, battlefield, graveyard, ..Spec::default() };
    scenario_with_n(compile(CARDS).unwrap(), vec![p0, Spec::default(), Spec::default()], Options::default())
}

/// Cast a card of P0's hand; the life P0 gained by the time everything has resolved.
fn cast(d: &mut Driver, name: &str) -> i64 {
    let v = view(d);
    let before = v.players[0].life;
    let o = v.players[0].hand.iter().find(|o| name_of(d, o) == name).expect("in hand").id;
    d.answer(Response::Cast(o));
    settle(d);
    view(d).players[0].life - before
}

fn creatures(d: &Driver) -> Vec<(Option<i32>, Option<i32>)> {
    view(d).battlefield.iter().filter(|o| o.power.is_some()).map(|o| (o.power, o.toughness)).collect()
}

/// "It's a black Zombie": an ability that triggers as a Zombie enters sees it. "It becomes": it doesn't.
/// CR: 611.2e
#[test]
fn what_it_is_is_seen_entering_what_it_becomes_is_not() {
    let mut d = game(vec!["Test Zombie Watcher"], vec!["Test Morph"], vec!["Test Raise Is", "Test Tell Black"]);
    assert_eq!(cast(&mut d, "Test Raise Is"), 10);
    assert_eq!(cast(&mut d, "Test Tell Black"), 1);
    let mut d = game(vec!["Test Zombie Watcher"], vec!["Test Morph"], vec!["Test Raise Becomes", "Test Tell Zombie"]);
    assert_eq!(cast(&mut d, "Test Raise Becomes"), 0);
    assert_eq!(cast(&mut d, "Test Tell Zombie"), 1);
}

/// What replaces how a Zombie enters judges the permanent it will be, each of several.
/// CR: 611.2e, 614.12
#[test]
fn a_replacement_of_how_it_enters_sees_it() {
    let mut d = game(vec!["Test Zombie Lord"], vec!["Test Morph", "Test Morph"], vec!["Test Raise Is"]);
    cast(&mut d, "Test Raise Is");
    assert_eq!(creatures(&d), [(Some(8), Some(8)); 2]);
}

/// The card it was in the graveyard was no Zombie.
/// CR: 611.2e, 603.10
#[test]
fn the_card_leaving_the_graveyard_isnt_one_yet() {
    let mut d = game(vec!["Test Grave Watcher"], vec!["Test Morph"], vec!["Test Raise Is"]);
    assert_eq!(cast(&mut d, "Test Raise Is"), 0);
}

/// A card that can't enter stays as it is, and is nothing more when it enters another time.
/// CR: 611.2e, 101.2
#[test]
fn one_that_cant_enter_is_unchanged_later() {
    let hand = vec!["Test Raise Is", "Test Tell Zombie", "Test Tell Zombie", "Test Shatter", "Test Raise Plain"];
    let mut d = game(vec!["Test Cage"], vec!["Test Morph"], hand);
    cast(&mut d, "Test Raise Is");
    assert_eq!(creatures(&d), []);
    assert_eq!(cast(&mut d, "Test Tell Zombie"), 0);
    cast(&mut d, "Test Shatter");
    cast(&mut d, "Test Raise Plain");
    assert_eq!(creatures(&d), [(Some(5), Some(5))]);
    assert_eq!(cast(&mut d, "Test Tell Zombie"), 0);
}

/// Exiled instead of entering, it isn't one in exile, nor when it comes back.
/// CR: 611.2e, 614.6
#[test]
fn one_exiled_instead_isnt_one() {
    let mut d = game(vec!["Test Priest"], vec!["Test Morph"], vec!["Test Raise Is", "Test Tell Zombie"]);
    cast(&mut d, "Test Raise Is");
    assert_eq!(view(&d).exile.len(), 1);
    assert_eq!(cast(&mut d, "Test Tell Zombie"), 0);
}

/// It is one for as long as it stays: the permanent it becomes after leaving isn't.
/// CR: 400.7
#[test]
fn it_ends_as_the_permanent_leaves() {
    let hand = vec!["Test Raise Is", "Test Blink", "Test Tell Zombie", "Test Tell Zombie"];
    let mut d = game(vec![], vec!["Test Morph"], hand);
    cast(&mut d, "Test Raise Is");
    assert_eq!(cast(&mut d, "Test Tell Zombie"), 1);
    cast(&mut d, "Test Blink");
    assert_eq!(cast(&mut d, "Test Tell Zombie"), 0);
}

/// Types, power and toughness, and an ability together; its own entering ability still triggers.
/// CR: 611.2e, 205.1b, 613.4b
#[test]
fn several_characteristics_at_once() {
    let mut d = game(vec![], vec!["Test Bear"], vec!["Test Raise Small", "Test Tell Flying"]);
    assert_eq!(cast(&mut d, "Test Raise Small"), 1000);
    assert_eq!(creatures(&d), [(Some(1), Some(1))]);
    assert_eq!(cast(&mut d, "Test Tell Flying"), 1);
}

/// Put there face down, it is a 2/2 with nothing of the card: no name, no subtype, no entering ability.
/// CR: 708.2a, 708.3
#[test]
fn put_face_down_it_is_a_2_2() {
    let mut d = game(vec![], vec!["Test Bear"], vec!["Test Down", "Test Tell Named"]);
    assert_eq!(cast(&mut d, "Test Down"), 0);
    assert_eq!(creatures(&d), [(Some(2), Some(2))]);
    assert_eq!(cast(&mut d, "Test Tell Named"), 0);
}

/// With the characteristics the effect lists, it has those, as it enters too; a copy of it has them.
/// CR: 708.2, 708.3, 707.2
#[test]
fn put_face_down_with_listed_characteristics() {
    let hand = vec!["Test Down Cyber", "Test Tell Artifact", "Test Copy", "Test Tell Artifact", "Test Tell Named"];
    let mut d = game(vec!["Test Zombie Watcher"], vec!["Test Bear"], hand);
    assert_eq!(cast(&mut d, "Test Down Cyber"), 10);
    assert_eq!(creatures(&d), [(Some(4), Some(3))]);
    assert_eq!(cast(&mut d, "Test Tell Artifact"), 1);
    assert_eq!(cast(&mut d, "Test Copy"), 10);
    assert_eq!(creatures(&d), [(Some(4), Some(3)); 2]);
    assert_eq!(cast(&mut d, "Test Tell Artifact"), 2);
    assert_eq!(cast(&mut d, "Test Tell Named"), 0);
}

/// From exile too (a card there face up).
/// CR: 708.3
#[test]
fn put_face_down_from_exile() {
    let mut d = game(vec![], vec!["Test Bear"], vec!["Test Entomb", "Test Down Exile", "Test Tell Artifact"]);
    cast(&mut d, "Test Entomb");
    assert_eq!(cast(&mut d, "Test Down Exile"), 0);
    assert_eq!(creatures(&d), [(Some(4), Some(3))]);
    assert_eq!(cast(&mut d, "Test Tell Artifact"), 1);
}

/// "It's a Forest land": no creature, and its only ability is that of a Forest.
/// CR: 708.2, 305.6
#[test]
fn a_face_down_forest_makes_green_mana() {
    let mut d = game(vec![], vec!["Test Bear"], vec!["Test Down Forest"]);
    cast(&mut d, "Test Down Forest");
    let v = view(&d);
    assert_eq!((v.battlefield.len(), v.battlefield[0].power), (1, None));
    let tap = legal(&d).into_iter().find(|r| matches!(r, Response::ActivateMana { .. })).expect("a mana ability");
    d.answer(tap);
    assert_eq!(d.game.pool(P0)[4], 1);
}

/// It isn't manifested: only a morph cost turns it face up, and then it is the card.
/// CR: 708.7, 708.8, 702.37e
#[test]
fn only_morph_turns_it_face_up() {
    let ups = |d: &Driver| legal(d).into_iter().filter(|r| matches!(r, Response::TurnFaceUp(_))).collect::<Vec<_>>();
    let mut d = game(vec![], vec!["Test Bear"], vec!["Test Down Cyber"]);
    cast(&mut d, "Test Down Cyber");
    assert_eq!(ups(&d), []);
    let mut d = game(vec![], vec!["Test Morph"], vec!["Test Down Cyber", "Test Tell Zombie"]);
    cast(&mut d, "Test Down Cyber");
    let up = ups(&d).pop().expect("morph {0}");
    d.answer(up);
    settle(&mut d);
    assert_eq!(creatures(&d), [(Some(5), Some(5))]);
    assert_eq!(cast(&mut d, "Test Tell Zombie"), 0);
}

/// The other players aren't told which card a face-down permanent from a hidden zone is.
/// CR: 708.5
#[test]
fn a_face_down_card_from_the_library_is_known_to_its_controller() {
    let src = r#"(card "Test Bear" (cost {0}) (types creature) (subtypes bear) (pt 2 2))
        (card "Test Steal" (cost {0}) (types sorcery)
          (spell (move (top-of-library you 1) :to battlefield :face-down
            :is ((set-types artifact creature) (set-base-pt 2 2)))))"#;
    let p0 = Spec { hand: vec!["Test Steal"], library: Some(vec!["Test Bear"; 20]), ..Spec::default() };
    let sides = vec![p0, Spec::default(), Spec::default()];
    let mut d = scenario_with_n(compile(src).unwrap(), sides, Options::default());
    cast(&mut d, "Test Steal");
    let seen = |p: PlayerId| d.game.view(Audience::Player(p)).battlefield[0].card.is_some();
    assert_eq!((seen(P0), seen(PlayerId(1)), seen(PlayerId(2))), (true, false, false));
}

/// What the form doesn't mean is refused, not ignored.
#[test]
fn refusals() {
    let spell = |s: &str| compile(&format!(r#"(card "X" (cost {{0}}) (types sorcery) (spell {s}))"#));
    let all = "(cards-in you graveyard creature)";
    for (form, why) in [
        (format!("(move {all} :to exile :is ((add-types artifact)))"), "611.2e"),
        (format!("(move {all} :to battlefield :is ())"), "611.2e"),
        (format!("(move {all} :to battlefield :is (add-types artifact))"), ":is (MOD"),
        (format!("(move {all} :to battlefield :is ((cant-block)))"), "characteristics"),
        (format!("(move {all} :to battlefield :is ((gain-control you)))"), ""),
        (format!("(move {all} :to battlefield :face-down :is ((add-types artifact)))"), "708.2"),
        (format!("(move {all} :to battlefield :face-down :is ((set-base-pt 2 2)))"), "lists its types"),
        (format!("(move {all} :to hand :face-down)"), "708.3"),
    ] {
        let e = spell(&form).expect_err(&form);
        assert!(e.contains(why), "{form}: {e}");
    }
}
