//! Form tests, families "Expressions" and "Predicates": small scenarios that would fail if a form
//! of the card language meant something else than the rules say. A test marked `ignore` with
//! "defect" states what the rules say and fails today.

use tcg_harness::{Driver, P0, P1, P2, Spec};
use tcg_kernel::*;

/// Helpers every scenario may put in a hand or on the battlefield.
const TOOLS: &str = r#"
(card "Test Bear" (cost {0}) (types creature) (subtypes bear) (colors green) (pt 2 2))
(card "Test Ox" (cost {0}) (types creature) (subtypes ox) (colors white) (pt 2 4))
(card "Test Golem" (cost {0}) (types artifact creature) (pt 1 1))
(card "Test Kill" (cost {0}) (types instant) (spell (target t (permanents any)) (destroy t)))
(card "Test Steal" (cost {0}) (types instant)
  (spell (target t (permanents any)) (effect :forever (affect t (control you)))))
(card "Test Borrow" (cost {0}) (types instant)
  (spell (target t (permanents any)) (effect :end-of-turn (affect t (control you)))))
(card "Test Stone" (cost {0}) (types instant)
  (spell (target t (permanents any)) (effect :forever (affect t (set-types artifact)))))
(card "Test Exile" (cost {0}) (types instant)
  (spell (target t (objects graveyard any)) (move t :to exile)))
(card "Test Bolt" (cost {0}) (types instant)
  (spell (target t (any-target)) (damage this 3 t)))
(card "Test Counter" (cost {0}) (types instant) (spell (target t (spells any)) (counter t)))
(card "Test Token" (cost {0}) (types instant)
  (spell (create-tokens 1 (token "Test Goblin" (types creature) (subtypes goblin) (colors red) (pt 1 1)))))
"#;

fn cards(src: &str) -> Vec<tcg_ir::CardDef> {
    let prelude = tcg_lang::load_prelude(&std::fs::read_to_string("../../cards/prelude.card").unwrap()).unwrap();
    tcg_lang::compile_source(&format!("{TOOLS}\n{src}"), &prelude).unwrap()
}

/// A scenario with only the cards named: no opening hands, libraries as given (last on top).
fn start(src: &str, sides: Vec<Spec>) -> Driver {
    tcg_harness::scenario_with_n(cards(src), sides, Options { scenario: true, ..Options::default() })
}

fn legal(d: &Driver) -> Vec<Response> {
    let mut out = Vec::new();
    d.game.legal(&mut out);
    out
}

fn hand<'a>(h: &[&'a str]) -> Spec<'a> {
    Spec { hand: h.to_vec(), ..Spec::default() }
}

fn side<'a>(b: &[&'a str], h: &[&'a str]) -> Spec<'a> {
    Spec { battlefield: b.to_vec(), hand: h.to_vec(), ..Spec::default() }
}

fn named(d: &Driver, name: &str) -> ObjectId {
    d.game
        .battlefield()
        .iter()
        .copied()
        .find(|&o| d.game.chars(o).is_some_and(|c| c.name == name))
        .unwrap_or_else(|| panic!("no {name} on the battlefield"))
}

fn at(o: ObjectId) -> [TargetChoice; 1] {
    [TargetChoice::Object(o)]
}

/// Until the stack is empty and a player has priority.
fn idle(d: &mut Driver) {
    d.pass_until(|g| g.stack_len() == 0 && matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Priority)));
}

/// Until `p` has priority.
fn prio(d: &mut Driver, p: PlayerId) {
    d.pass_until(|g| g.pending().is_some_and(|x| x.decider == p && matches!(x.kind, DecisionKind::Priority)));
}

/// `p` casts `name` and it resolves.
fn run(d: &mut Driver, p: PlayerId, name: &str, targets: &[TargetChoice]) {
    prio(d, p);
    d.cast(p, name, targets, vec![]);
    idle(d);
}

/// The life `p` gains from casting `name`: what the probe's expression was worth.
fn worth(d: &mut Driver, p: PlayerId, name: &str, targets: &[TargetChoice]) -> i64 {
    prio(d, p);
    let before = d.game.life(p);
    run(d, p, name, targets);
    d.game.life(p) - before
}

/// "Test Probe": an instant whose controller gains the value of the expression.
fn probe(expr: &str) -> String {
    format!(r#"(card "Test Probe" (cost {{0}}) (types instant) (spell (gain-life you {expr})))"#)
}

/// "Test Probe": an instant whose controller gains 1 life if the condition holds.
fn ask(cond: &str) -> String {
    format!(r#"(card "Test Probe" (cost {{0}}) (types instant) (spell (if {cond} (gain-life you 1))))"#)
}

/// "Test Probe": an instant whose controller gains 1 life for each permanent that matches.
fn count(pred: &str) -> String {
    probe(&format!("(count (permanents {pred}))"))
}

fn to_attackers(d: &mut Driver) {
    d.pass_until(|g| matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Declare(DeclareKind::Attackers))));
}

fn done(d: &mut Driver) {
    if matches!(d.game.pending().map(|p| &p.kind), Some(DecisionKind::Declare(_))) && legal(d).contains(&Response::Done)
    {
        d.answer(Response::Done);
    }
}

fn attack(d: &mut Driver, attacker: ObjectId, defender: PlayerId) {
    to_attackers(d);
    d.answer(Response::Attack { attacker, defender });
    done(d);
}

/// Until the precombat main phase of turn `n`, its player with priority.
fn turn(d: &mut Driver, n: u32) {
    d.pass_until(|g| {
        g.turn_number() >= n
            && g.step() == Some(Step::PrecombatMain)
            && matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Priority))
    });
}

// ---------------------------------------------------------------------------------------------
// this-turn, last-turn

const ATTACKED: &str = "(this-turn (attacks _ (and creature (controlled-by you))))";

/// Creatures you attacked with this turn: one that has died since still counts.
/// CR: 608.2i
#[test]
fn this_turn_attacks_counts_a_dead_attacker() {
    let mut d = start(&probe(ATTACKED), vec![side(&["Test Bear"], &["Test Probe", "Test Kill"]), Spec::default()]);
    let bear = named(&d, "Test Bear");
    attack(&mut d, bear, P1);
    run(&mut d, P0, "Test Kill", &at(bear));
    assert_eq!(worth(&mut d, P0, "Test Probe", &[]), 1);
}

/// The rule's own example: the attacker is no longer a creature.
/// CR: 608.2i
#[test]
fn this_turn_attacks_counts_an_attacker_no_longer_a_creature() {
    let mut d = start(&probe(ATTACKED), vec![side(&["Test Bear"], &["Test Probe", "Test Stone"]), Spec::default()]);
    let bear = named(&d, "Test Bear");
    attack(&mut d, bear, P1);
    run(&mut d, P0, "Test Stone", &at(bear));
    assert_eq!(worth(&mut d, P0, "Test Probe", &[]), 1);
}

/// An attacker another player has gained control of: attacked under its first controller's
/// control, not the thief's.
/// CR: 608.2i
#[test]
fn this_turn_attacks_counts_for_the_player_who_attacked() {
    let mut d =
        start(&probe(ATTACKED), vec![side(&["Test Bear"], &["Test Probe"]), hand(&["Test Probe", "Test Steal"])]);
    let bear = named(&d, "Test Bear");
    attack(&mut d, bear, P1);
    run(&mut d, P1, "Test Steal", &at(bear));
    assert_eq!(worth(&mut d, P0, "Test Probe", &[]), 1, "you attacked with it");
    assert_eq!(worth(&mut d, P1, "Test Probe", &[]), 0, "the thief didn't");
}

const PINGER: &str = r#"(card "Test Pinger" (cost {0}) (types artifact creature) (pt 1 1)
  (activated (cost {0}) (target p (players)) (damage this 1 p)))"#;

/// "Damage dealt this turn by a creature you control": the source was yours then.
fn damage_source_after(how: Option<&str>) -> (i64, i64) {
    let src = format!(
        "{PINGER}\n{}",
        probe("(this-turn (dealt-damage :source (_ (and creature (controlled-by you))) :to-player (_ (players))))")
    );
    let mut d = start(
        &src,
        vec![side(&["Test Pinger"], &["Test Probe"]), hand(&["Test Kill", "Test Steal", "Test Stone", "Test Probe"])],
    );
    let s = named(&d, "Test Pinger");
    d.activate(s);
    d.answer(Response::Target(TargetChoice::Player(P1)));
    idle(&mut d);
    assert_eq!(d.game.life(P1), 19);
    if let Some(h) = how {
        run(&mut d, P1, h, &at(s));
    }
    let a = worth(&mut d, P0, "Test Probe", &[]);
    (a, worth(&mut d, P1, "Test Probe", &[]))
}

/// The source unchanged, or dead since.
/// CR: 608.2i
#[test]
fn this_turn_damage_source_that_died() {
    assert_eq!(damage_source_after(None), (1, 0));
    assert_eq!(damage_source_after(Some("Test Kill")), (1, 0));
}

/// The source under another player's control since.
/// CR: 608.2i
#[test]
fn this_turn_damage_source_that_was_stolen() {
    assert_eq!(damage_source_after(Some("Test Steal")), (1, 0));
}

/// The source no longer a creature.
/// CR: 608.2i
#[test]
fn this_turn_damage_source_that_changed_type() {
    assert_eq!(damage_source_after(Some("Test Stone")), (1, 0));
}

/// "A creature an opponent controls was dealt damage this turn": as it was then.
fn damaged_object_after(how: Option<&str>) -> i64 {
    let src = probe("(this-turn (dealt-damage :to-object (_ (and creature (controlled-by (opponents))))))");
    let mut d = start(
        &src,
        vec![hand(&["Test Bolt", "Test Probe", "Test Kill", "Test Steal", "Test Stone"]), side(&["Test Ox"], &[])],
    );
    let ox = named(&d, "Test Ox");
    run(&mut d, P0, "Test Bolt", &at(ox));
    if let Some(h) = how {
        run(&mut d, P0, h, &at(ox));
    }
    worth(&mut d, P0, "Test Probe", &[])
}

/// The damaged creature unchanged, or dead since.
/// CR: 608.2i
#[test]
fn this_turn_damaged_object_that_died() {
    assert_eq!(damaged_object_after(None), 1);
    assert_eq!(damaged_object_after(Some("Test Kill")), 1);
}

/// The damaged creature under another player's control, or no longer a creature.
/// CR: 608.2i
#[test]
fn this_turn_damaged_object_that_changed() {
    assert_eq!(damaged_object_after(Some("Test Steal")), 1);
    assert_eq!(damaged_object_after(Some("Test Stone")), 1);
}

/// "Discarded a card this turn" still holds after the card leaves the graveyard.
/// CR: 608.2i, 701.9a
#[test]
fn this_turn_discarded_after_the_card_left_the_graveyard() {
    let src = format!(
        "{}\n{}",
        r#"(card "Test Dump" (cost {0}) (types instant)
  (spell (discard (cards-in you hand (name "Test Bear")))))"#,
        probe("(this-turn (discarded _ (owned-by you)))")
    );
    let mut d = start(&src, vec![hand(&["Test Dump", "Test Bear", "Test Probe", "Test Exile"]), Spec::default()]);
    run(&mut d, P0, "Test Dump", &[]);
    let dumped = d.game.view(Audience::Omniscient).players[0].graveyard.clone();
    let bear = dumped.iter().find(|o| d.game.chars(o.id).unwrap().name == "Test Bear").unwrap().id;
    run(&mut d, P0, "Test Exile", &at(bear));
    assert_eq!(worth(&mut d, P0, "Test Probe", &[]), 1);
}

/// "A creature card was put into your graveyard from anywhere this turn" (milled) still holds
/// after the card is exiled from there.
/// CR: 608.2i
#[test]
fn this_turn_moves_after_the_card_left_the_graveyard() {
    let src = format!(
        "{}\n{}",
        r#"(card "Test Mill" (cost {0}) (types instant) (spell (mill you 1)))"#,
        probe("(this-turn (moves _ (and creature (owned-by you)) :to graveyard))")
    );
    let spec = Spec {
        hand: vec!["Test Mill", "Test Probe", "Test Exile"],
        library: Some(vec!["Plains", "Test Bear"]),
        ..Spec::default()
    };
    let mut d = start(&src, vec![spec, Spec::default()]);
    run(&mut d, P0, "Test Mill", &[]);
    let v = d.game.view(Audience::Omniscient).players[0].graveyard.clone();
    let bear = v.iter().find(|o| d.game.chars(o.id).unwrap().name == "Test Bear").expect("milled").id;
    run(&mut d, P0, "Test Exile", &at(bear));
    assert_eq!(worth(&mut d, P0, "Test Probe", &[]), 1);
}

/// A creature that died counts for its last controller, not its owner.
/// CR: 608.2i, 603.10a
#[test]
fn this_turn_dies_reads_the_controller_then() {
    let src = probe("(this-turn (dies _ (and creature (controlled-by you))))");
    let mut d =
        start(&src, vec![side(&["Test Bear"], &["Test Probe"]), hand(&["Test Steal", "Test Kill", "Test Probe"])]);
    let bear = named(&d, "Test Bear");
    run(&mut d, P1, "Test Steal", &at(bear));
    run(&mut d, P1, "Test Kill", &at(bear));
    assert_eq!(worth(&mut d, P0, "Test Probe", &[]), 0, "it died under P1's control");
    assert_eq!(worth(&mut d, P1, "Test Probe", &[]), 1);
}

/// Spells you cast this turn: countered, resolved and stolen, resolved and dead, all count for
/// the player who cast them, as what they were.
/// CR: 608.2i, 601.2i
#[test]
fn this_turn_casts_after_the_spell_is_gone() {
    let src = probe("(this-turn (casts _ creature :by you))");
    for how in [None, Some("Test Kill"), Some("Test Steal"), Some("Test Stone"), Some("Test Counter")] {
        let mut d = start(
            &src,
            vec![
                hand(&["Test Bear", "Test Probe"]),
                hand(&["Test Kill", "Test Steal", "Test Stone", "Test Counter", "Test Probe"]),
            ],
        );
        d.cast(P0, "Test Bear", &[], vec![]);
        if how == Some("Test Counter") {
            let s = d.game.stack_top().unwrap();
            run(&mut d, P1, "Test Counter", &at(s));
        } else {
            idle(&mut d);
            if let Some(h) = how {
                let w = named(&d, "Test Bear");
                run(&mut d, P1, h, &at(w));
            }
        }
        assert_eq!(worth(&mut d, P0, "Test Probe", &[]), 1, "{how:?}");
        assert_eq!(worth(&mut d, P1, "Test Probe", &[]), 0, "{how:?}");
    }
}

/// P0 casts P1's creature card from P1's hand; the counts of P0's and P1's casts.
fn casts_of_anothers_card(form: &str, next_turn: bool, dies: bool) -> (i64, i64) {
    let src = format!(
        "{}\n{}",
        probe(&format!("({form} (casts _ creature :by you))")),
        r#"(card "Test Heist" (cost {0}) (types instant)
  (spell (for-each c (objects hand creature) (play-free c))))"#
    );
    let mut d = start(&src, vec![hand(&["Test Heist", "Test Kill", "Test Probe"]), hand(&["Test Bear", "Test Probe"])]);
    d.cast(P0, "Test Heist", &[], vec![]);
    for _ in 0..20 {
        match d.pending() {
            DecisionKind::YesNo { .. } => d.answer(Response::Bool(true)),
            DecisionKind::Priority if d.game.stack_len() == 0 => break,
            DecisionKind::Priority => d.answer(Response::Pass),
            _ => {
                let l = legal(&d);
                d.answer(l[0].clone());
            }
        }
    }
    let bear = named(&d, "Test Bear");
    assert_eq!(d.game.chars(bear).unwrap().controller, P0);
    if dies {
        run(&mut d, P0, "Test Kill", &at(bear));
    }
    if next_turn {
        turn(&mut d, 2);
    }
    let a = worth(&mut d, P0, "Test Probe", &[]);
    (a, worth(&mut d, P1, "Test Probe", &[]))
}

/// A spell cast from another player's hand this turn counts for the caster, not its owner.
/// CR: 608.2i, 601.2a, 112.2
#[test]
fn this_turn_casts_of_anothers_card() {
    assert_eq!(casts_of_anothers_card("this-turn", false, false), (1, 0));
}

/// The same the turn after, the creature still there.
/// CR: 608.2i, 601.2a, 112.2
#[test]
fn last_turn_casts_of_anothers_card() {
    assert_eq!(casts_of_anothers_card("last-turn", true, false), (1, 0));
}

/// The same the turn after, the creature dead by then (its card in its owner's graveyard).
/// CR: 608.2i, 601.2a, 112.2
#[test]
fn last_turn_casts_of_anothers_card_that_died() {
    assert_eq!(casts_of_anothers_card("last-turn", true, true), (1, 0));
}

/// Last turn's casts, for the player who cast the spell, though the permanent it became has since
/// been stolen.
/// CR: 608.2i, 601.2i
#[test]
fn last_turn_casts_after_the_permanent_was_stolen() {
    let src = probe("(last-turn (casts _ creature :by you))");
    let mut d = start(&src, vec![hand(&["Test Bear", "Test Probe"]), hand(&["Test Steal", "Test Probe"])]);
    run(&mut d, P0, "Test Bear", &[]);
    let bear = named(&d, "Test Bear");
    run(&mut d, P1, "Test Steal", &at(bear));
    turn(&mut d, 2);
    assert_eq!(worth(&mut d, P0, "Test Probe", &[]), 1);
    assert_eq!(worth(&mut d, P1, "Test Probe", &[]), 0);
}

/// Creatures that died last turn: a token counts.
/// CR: 608.2i
#[test]
fn last_turn_dies_token() {
    let src = probe("(last-turn (dies _ creature))");
    let mut d = start(&src, vec![hand(&["Test Token", "Test Kill", "Test Probe"]), Spec::default()]);
    run(&mut d, P0, "Test Token", &[]);
    let t = named(&d, "Test Goblin");
    run(&mut d, P0, "Test Kill", &at(t));
    turn(&mut d, 2);
    assert_eq!(worth(&mut d, P0, "Test Probe", &[]), 1);
}

/// Creatures that died last turn under your control: the controller then, not the owner.
/// CR: 608.2i
#[test]
fn last_turn_dies_reads_the_controller_then() {
    let src = probe("(last-turn (dies _ (and creature (controlled-by you))))");
    let mut d =
        start(&src, vec![side(&["Test Bear"], &["Test Probe"]), hand(&["Test Steal", "Test Kill", "Test Probe"])]);
    let bear = named(&d, "Test Bear");
    run(&mut d, P1, "Test Steal", &at(bear));
    run(&mut d, P1, "Test Kill", &at(bear));
    turn(&mut d, 2);
    assert_eq!(worth(&mut d, P0, "Test Probe", &[]), 0);
    assert_eq!(worth(&mut d, P1, "Test Probe", &[]), 1);
}

/// "If a creature entered under your control last turn" (Ephara), what happened to it since.
fn entered_last_turn(card: &str, name: &str, how: Option<&str>) -> (i64, i64) {
    let src = probe("(last-turn (enters _ (and creature (controlled-by you))))");
    let mut d =
        start(&src, vec![hand(&[card, "Test Probe"]), hand(&["Test Kill", "Test Steal", "Test Stone", "Test Probe"])]);
    run(&mut d, P0, card, &[]);
    if let Some(h) = how {
        let o = named(&d, name);
        run(&mut d, P1, h, &at(o));
    }
    turn(&mut d, 2);
    let a = worth(&mut d, P0, "Test Probe", &[]);
    (a, worth(&mut d, P1, "Test Probe", &[]))
}

/// Unchanged, or a card that has died since.
/// CR: 608.2i
#[test]
fn last_turn_enters_and_died() {
    assert_eq!(entered_last_turn("Test Bear", "Test Bear", None), (1, 0));
    assert_eq!(entered_last_turn("Test Bear", "Test Bear", Some("Test Kill")), (1, 0));
    assert_eq!(entered_last_turn("Test Token", "Test Goblin", None), (1, 0));
}

/// A token that has died since.
/// CR: 608.2i
#[test]
fn last_turn_enters_token_that_died() {
    assert_eq!(entered_last_turn("Test Token", "Test Goblin", Some("Test Kill")), (1, 0));
}

/// Stolen since.
/// CR: 608.2i
#[test]
fn last_turn_enters_and_stolen() {
    assert_eq!(entered_last_turn("Test Bear", "Test Bear", Some("Test Steal")), (1, 0));
}

/// No longer a creature.
/// CR: 608.2i
#[test]
fn last_turn_enters_and_changed_type() {
    assert_eq!(entered_last_turn("Test Bear", "Test Bear", Some("Test Stone")), (1, 0));
}

/// `last-turn` is the previous turn, whoever's it was, and not the one before.
/// CR: 500.1, 608.2i
#[test]
fn last_turn_is_the_previous_turn_only() {
    let src = probe("(last-turn (casts _ (name \"Test Bear\")))");
    let mut d = start(&src, vec![hand(&["Test Bear", "Test Probe", "Test Probe"]), Spec::default()]);
    run(&mut d, P0, "Test Bear", &[]);
    turn(&mut d, 2);
    assert_eq!(worth(&mut d, P0, "Test Probe", &[]), 1);
    turn(&mut d, 3);
    assert_eq!(worth(&mut d, P0, "Test Probe", &[]), 0);
}

const TOUCH: &str = r#"(card "Test Touch" (cost {0}) (types instant)
  (spell (target t (permanents creature)) (tap t) (put-counters t +1/+1 1)))"#;

/// "A creature became tapped this turn", "counters were put on a creature this turn": after it
/// died.
/// CR: 608.2i
#[test]
fn this_turn_tap_and_counters_after_it_died() {
    let src = format!(
        "{TOUCH}\n{}",
        probe("(+ (* 10 (this-turn (becomes-tapped _ creature))) (this-turn (counters-put _ creature)))")
    );
    let mut d = start(&src, vec![side(&["Test Bear"], &["Test Touch", "Test Probe", "Test Kill"]), Spec::default()]);
    let bear = named(&d, "Test Bear");
    run(&mut d, P0, "Test Touch", &at(bear));
    run(&mut d, P0, "Test Kill", &at(bear));
    assert_eq!(worth(&mut d, P0, "Test Probe", &[]), 11);
}

/// "Counters were put on a tapped creature this turn", after it died: the creature is judged as
/// it was when the counters were put on it (tapped), not as the card it became in the graveyard
/// (400.7: a new object, untapped). Found by the step-6 invariant 4 (a follow to the new object
/// with no reason: the move was in a later batch than the counters); `follow` now enforces
/// `SameBatch`. Scenarios run checked, so the follow is verified here too.
/// CR: 608.2i, 400.7, 122.6
#[test]
fn this_turn_counters_on_a_creature_that_died_judged_as_it_was() {
    let src = format!("{TOUCH}\n{}", probe("(this-turn (counters-put _ (and creature tapped)))"));
    let mut d = start(&src, vec![side(&["Test Bear"], &["Test Touch", "Test Probe", "Test Kill"]), Spec::default()]);
    let bear = named(&d, "Test Bear");
    run(&mut d, P0, "Test Touch", &at(bear));
    run(&mut d, P0, "Test Kill", &at(bear));
    assert_eq!(worth(&mut d, P0, "Test Probe", &[]), 1);
}

/// A step that began last turn, of the player whose turn it was.
/// CR: 608.2i, 102.1
#[test]
fn last_turn_step_begins_of_that_turns_player() {
    let src = probe("(last-turn (step-begins upkeep :of you))");
    let mut d = start(&src, vec![hand(&["Test Probe"]), hand(&["Test Probe"])]);
    turn(&mut d, 3);
    assert_eq!(worth(&mut d, P1, "Test Probe", &[]), 1, "turn 2 was P1's");
    assert_eq!(worth(&mut d, P0, "Test Probe", &[]), 0);
}

/// An undone action never happened: a creature sacrificed and life paid for mana to a spell whose
/// casting is cancelled aren't part of the turn's history.
/// CR: 734.1
#[test]
fn this_turn_ignores_undone_actions() {
    let src = format!(
        "{}\n{}",
        r#"(card "Test Altar" (cost {0}) (types artifact)
  (activated (cost (sacrifice _ (permanents creature)) (pay-life 2)) (add-mana you {B})))
(card "Test Costly" (cost {2}{B}) (types sorcery) (spell (draw you 1)))"#,
        probe("(+ (* 10 (this-turn (dies _ creature))) (life-lost-this-turn you))")
    );
    let mut d = start(
        &src,
        vec![
            side(&["Test Altar", "Test Bear", "Swamp", "Swamp", "Swamp"], &["Test Costly", "Test Probe"]),
            Spec::default(),
        ],
    );
    let altar = named(&d, "Test Altar");
    let costly = d.find(P0, "Test Costly", false);
    d.answer(Response::Cast(costly));
    let r = legal(&d)
        .into_iter()
        .find(|r| matches!(r, Response::ActivateMana { source, .. } if *source == altar))
        .expect("the altar's mana ability");
    d.answer(r);
    for _ in 0..20 {
        if d.game.paying().is_none() || matches!(d.pending(), DecisionKind::ManaAbilities) {
            break;
        }
        let l = legal(&d);
        let r = l.iter().find(|r| matches!(r, Response::PayPart(_) | Response::Object(_))).expect("pay");
        d.answer(r.clone());
    }
    assert!(
        !d.game.battlefield().iter().any(|&o| d.game.chars(o).is_some_and(|c| c.name == "Test Bear")),
        "sacrificed"
    );
    while legal(&d).contains(&Response::Cancel) {
        d.answer(Response::Cancel);
    }
    let _ = named(&d, "Test Bear");
    assert_eq!(d.game.life(P0), 20);
    assert_eq!(worth(&mut d, P0, "Test Probe", &[]), 0);
}

/// Last turn's death of a creature under another player's control, when nothing that outlives the
/// turn refers to it any more.
/// CR: 608.2i, 603.10a
#[test]
fn last_turn_dies_borrowed_creature() {
    let src = probe("(last-turn (dies _ (and creature (controlled-by you))))");
    let mut d =
        start(&src, vec![side(&["Test Bear"], &["Test Probe"]), hand(&["Test Borrow", "Test Kill", "Test Probe"])]);
    let bear = named(&d, "Test Bear");
    run(&mut d, P1, "Test Borrow", &at(bear));
    run(&mut d, P1, "Test Kill", &at(bear));
    turn(&mut d, 2);
    assert_eq!(worth(&mut d, P0, "Test Probe", &[]), 0, "its owner didn't control it");
    assert_eq!(worth(&mut d, P1, "Test Probe", &[]), 1);
}

// ---------------------------------------------------------------------------------------------
// last known information of a specific object

/// The worth of EXPR in the ability of an altar that sacrifices the creature named as its cost,
/// with `s` the sacrificed creature.
fn altar(extra: &str, expr: &str, battlefield: &[&str], victim: &str) -> i64 {
    let src = format!(
        "{extra}\n{DUO}\n{}",
        format_args!(
            r#"(card "Test Altar" (cost {{0}}) (types enchantment)
  (activated (cost (sacrifice s (permanents (name "{victim}")))) (gain-life you {expr})))"#
        )
    );
    let mut b = vec!["Test Altar"];
    b.extend(battlefield);
    let mut d = start(&src, vec![side(&b, &["Test Touch"]), Spec::default()]);
    if extra.contains("Test Touch") {
        let v = named(&d, victim);
        run(&mut d, P0, "Test Touch", &at(v));
    }
    use_altar(&mut d, victim)
}

fn use_altar(d: &mut Driver, victim: &str) -> i64 {
    let a = named(d, "Test Altar");
    let v = named(d, victim);
    let before = d.game.life(P0);
    d.activate(a);
    pay_with(d, v);
    idle(d);
    d.game.life(P0) - before
}

/// Pay a cost with this object where one is chosen.
fn pay_with(d: &mut Driver, o: ObjectId) {
    for _ in 0..20 {
        if matches!(d.pending(), DecisionKind::Priority) {
            break;
        }
        let l = legal(d);
        let r = l
            .iter()
            .find(|r| **r == Response::Object(o))
            .or_else(|| l.iter().find(|r| matches!(r, Response::PayPart(_) | Response::Object(_))))
            .expect("pay")
            .clone();
        d.answer(r);
    }
}

const DUO: &str = r#"(card "Test Duo" (cost {0}) (types artifact creature) (subtypes bear ox) (colors white green) (pt 1 1))
(card "Test Weak" (cost {0}) (types creature) (pt -2 3))"#;

/// "Shares a color with the sacrificed creature": its colors as it last existed.
/// CR: 608.2h, 105.2
#[test]
fn shares_color_with_a_sacrificed_creature() {
    let n = altar(
        TOUCH,
        "(count (permanents (and creature (shares-color-with s))))",
        &["Test Duo", "Test Bear", "Test Ox", "Test Golem"],
        "Test Duo",
    );
    assert_eq!(n, 2);
}

/// "Shares a creature type with the sacrificed creature".
/// CR: 608.2h, 205.3m
#[test]
fn shares_creature_type_with_a_sacrificed_creature() {
    let n = altar(
        TOUCH,
        "(count (permanents (and creature (shares-creature-type-with s))))",
        &["Test Duo", "Test Bear", "Test Ox", "Test Golem"],
        "Test Duo",
    );
    assert_eq!(n, 2);
}

/// "Shares a card type with the sacrificed creature".
/// CR: 608.2h, 205.2a
#[test]
fn shares_type_with_a_sacrificed_creature() {
    let n = altar(
        TOUCH,
        "(count (permanents (shares-type-with s)))",
        &["Test Duo", "Test Bear", "Test Ox", "Test Golem"],
        "Test Duo",
    );
    assert_eq!(n, 3);
}

/// The colors, card types and names of a sacrificed permanent.
/// CR: 608.2h, 105.1, 205.2a, 201.2b
#[test]
fn colors_types_and_names_among_a_sacrificed_permanent() {
    let n = altar(
        TOUCH,
        "(+ (* 100 (colors-among s)) (+ (* 10 (card-types-among s)) (names-among s)))",
        &["Test Duo"],
        "Test Duo",
    );
    assert_eq!(n, 221);
}

const KINDS: &str = r#"(card "Test Touch" (cost {0}) (types instant)
  (spell (target t (permanents creature)) (put-counters t +1/+1 2) (put-counters t charge 1) (put-counters t stun 1)
    (remove-counters t stun 1)))"#;

/// The number of kinds of counters: a kind with none left isn't one.
/// CR: 122.1
#[test]
fn counter_kinds_of_a_permanent() {
    let src = format!("{KINDS}\n{}", probe("(sum-over c (permanents creature) (+ 1 (counter-kinds c)))"));
    let mut d = start(&src, vec![side(&["Test Bear", "Test Ox"], &["Test Touch", "Test Probe"]), Spec::default()]);
    let bear = named(&d, "Test Bear");
    run(&mut d, P0, "Test Touch", &at(bear));
    assert_eq!(worth(&mut d, P0, "Test Probe", &[]), 4, "two kinds on the Bear, none on the Ox");
}

/// The number of kinds of counters on a sacrificed creature, as `counters` reads it.
/// CR: 608.2h, 122.1
#[test]
fn counter_kinds_of_a_sacrificed_creature() {
    assert_eq!(altar(KINDS, "(counters s any)", &["Test Bear"], "Test Bear"), 3);
    assert_eq!(altar(KINDS, "(counter-kinds s)", &["Test Bear"], "Test Bear"), 2);
}

/// A sacrificed creature's power, when negative, and its toughness.
/// CR: 608.2h, 208.1, 107.1b
#[test]
fn negative_power_of_a_sacrificed_creature() {
    assert_eq!(altar(TOUCH, "(+ 10 (power s))", &["Test Weak"], "Test Weak"), 9, "-2, one +1/+1 counter");
    assert_eq!(altar(TOUCH, "(toughness s)", &["Test Weak"], "Test Weak"), 4);
    assert_eq!(altar(TOUCH, "(power s)", &["Test Weak"], "Test Weak"), 0, "a negative amount of life is none");
}

const WAS_AURA: &str = r#"(card "Test Touch" (cost {0}) (types enchantment) (subtypes aura) (enchant creature))"#;

/// "If the sacrificed creature was enchanted".
/// CR: 608.2h, 303.4b
#[test]
fn was_enchanted() {
    assert_eq!(altar(WAS_AURA, "(count (when (was s enchanted) (players)))", &["Test Bear"], "Test Bear"), 2);
}

/// "If the sacrificed creature was attacking", and "unblocked".
/// CR: 608.2h, 508.1k, 506.4
#[test]
fn was_attacking() {
    for (pred, step) in [("attacking", Step::DeclareAttackers), ("unblocked", Step::DeclareBlockers)] {
        let src = format!(
            r#"(card "Test Altar" (cost {{0}}) (types enchantment)
  (activated (cost (sacrifice s (permanents creature))) (if (was s {pred}) (gain-life you 1))))"#
        );
        let mut d = start(&src, vec![side(&["Test Altar", "Test Bear"], &[]), side(&["Test Ox"], &[])]);
        let bear = named(&d, "Test Bear");
        attack(&mut d, bear, P1);
        d.pass_until(|g| {
            g.step() == Some(step) && g.pending().is_some_and(|p| p.decider == P0 && p.kind == DecisionKind::Priority)
        });
        assert_eq!(use_altar(&mut d, "Test Bear"), 1, "{pred}");
    }
}

/// "Whenever an attacking / enchanted / blocking creature dies" looks back.
/// CR: 603.10a, 506.4
#[test]
fn dies_attacking_blocking_enchanted() {
    for (pred, victim, expect) in [
        ("attacking", "Test Bear", 1),
        ("attacking", "Test Ox", 0),
        ("blocking", "Test Ox", 1),
        ("blocking", "Test Bear", 0),
        ("enchanted", "Test Bear", 1),
        ("tapped", "Test Bear", 1),
    ] {
        let src = format!(
            r#"(card "Test Witness" (cost {{0}}) (types enchantment)
  (triggered (dies _ (and creature {pred})) (gain-life you 1)))
(card "Test Charm" (cost {{0}}) (types enchantment) (subtypes aura) (enchant creature))"#
        );
        let mut d = start(
            &src,
            vec![side(&["Test Witness", "Test Bear"], &["Test Charm", "Test Kill"]), side(&["Test Ox"], &[])],
        );
        let (bear, ox) = (named(&d, "Test Bear"), named(&d, "Test Ox"));
        run(&mut d, P0, "Test Charm", &at(bear));
        attack(&mut d, bear, P1);
        d.pass_until(|g| matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Declare(DeclareKind::Blockers))));
        d.answer(Response::Block { blocker: ox, attacker: bear });
        done(&mut d);
        let v = if victim == "Test Bear" { bear } else { ox };
        run(&mut d, P0, "Test Kill", &at(v));
        assert_eq!(d.game.life(P0) - 20, expect, "{pred} {victim}");
    }
}

/// "Sacrifice this Aura: enchanted player loses 3 life": the player it enchanted.
/// CR: 608.2h, 303.4b
#[test]
fn enchanted_player_of_a_sacrificed_curse() {
    let src = r#"(card "Test Curse" (cost {0}) (types enchantment) (subtypes aura curse) (enchant player)
  (activated (cost (sacrifice _ (permanents (is this)))) (lose-life (enchanted-player) 3)))"#;
    let mut d = start(src, vec![hand(&["Test Curse"]), Spec::default(), Spec::default()]);
    run(&mut d, P0, "Test Curse", &[TargetChoice::Player(P2)]);
    let c = named(&d, "Test Curse");
    d.activate(c);
    pay_with(&mut d, c);
    idle(&mut d);
    assert_eq!((d.game.life(P0), d.game.life(P1), d.game.life(P2)), (20, 20, 17));
}

// ---------------------------------------------------------------------------------------------
// objects in other zones

/// The bottom N cards, bottom first; all of them if fewer; none for zero or a negative number.
/// CR: 401.1, 107.1b
#[test]
fn bottom_of_library() {
    let lib = vec!["Plains", "Island", "Test Bear", "Test Ox"]; // the last is the top
    for (expr, expect) in [
        ("(count (cards-in you library (and (is (bottom-of-library you 1)) (name \"Plains\"))))", 1),
        ("(count (cards-in you library (and (is (bottom-of-library you 2)) land)))", 2),
        ("(count (cards-in you library (and (is (bottom-of-library you 2)) creature)))", 0),
        ("(count (bottom-of-library you 9))", 4),
        ("(count (bottom-of-library you 0))", 0),
        ("(count (bottom-of-library you (- 1 2)))", 0),
        ("(count (top-of-library you (- 1 2)))", 0),
        ("(count (cards-in you library (and (is (top-of-library you 1)) (name \"Test Ox\"))))", 1),
        ("(count (library-until you land))", 3),
        ("(count (library-until you planeswalker))", 4),
        ("(count (library-until you any))", 1),
    ] {
        let p0 = Spec { hand: vec!["Test Probe"], library: Some(lib.clone()), ..Spec::default() };
        let mut d = start(&probe(expr), vec![p0, Spec::default()]);
        assert_eq!(worth(&mut d, P0, "Test Probe", &[]), expect, "{expr}");
    }
}

/// Cellar Door's shape with an empty library: nothing moves.
/// CR: 609.3
#[test]
fn bottom_of_an_empty_library() {
    let src = r#"(card "Test Probe" (cost {0}) (types instant)
  (spell (as m (move (bottom-of-library you 1) :to graveyard)) (gain-life you (+ 1 (count m)))))"#;
    let p0 = Spec { hand: vec!["Test Probe"], library: Some(vec![]), ..Spec::default() };
    let mut d = start(src, vec![p0, Spec::default()]);
    assert_eq!(worth(&mut d, P0, "Test Probe", &[]), 1);
}

fn commander_game() -> Options {
    Options {
        scenario: true,
        commander: Some(CommanderOptions { check_decks: false, ..CommanderOptions::default() }),
        ..Options::default()
    }
}

const CHIEF: &str = r#"(card "Test Chief" (cost {0}) (supertypes legendary) (types creature) (pt 2 2))
(card "Test Put" (cost {0}) (types instant) (spell (target t (permanents any)) (move t :to hand)))
(card "Test Tuck" (cost {0}) (types instant) (spell (target t (permanents any)) (move t :to library :position bottom)))
(card "Test Twin" (cost {0}) (types instant)
  (spell (target t (permanents any)) (create-token-copy t :except ((remove-supertypes legendary)))))"#;

/// Your commanders, in every zone; another player's control of one doesn't make it theirs; a copy
/// of one isn't a commander.
/// CR: 903.3, 903.3e
#[test]
fn commanders_of_in_every_zone() {
    let src = format!("{CHIEF}\n{}", probe("(+ (* 10 (count (commanders-of you))) (count (permanents commander)))"));
    let build = || {
        let p0 = Spec {
            hand: vec!["Test Probe", "Test Probe", "Test Probe", "Test Put", "Test Tuck", "Test Kill", "Test Twin"],
            commanders: vec!["Test Chief"],
            ..Spec::default()
        };
        let mut d =
            tcg_harness::scenario_with_n(cards(&src), vec![p0, hand(&["Test Steal", "Test Probe"])], commander_game());
        let chief = d.game.view(Audience::Omniscient).command[0].id;
        d.answer(Response::Cast(chief));
        d.pay(vec![]);
        d
    };
    let mut d = build();
    assert_eq!(worth(&mut d, P0, "Test Probe", &[]), 10, "on the stack");
    let mut d = build();
    idle(&mut d);
    let chief = named(&d, "Test Chief");
    run(&mut d, P0, "Test Twin", &at(chief));
    assert_eq!(worth(&mut d, P0, "Test Probe", &[]), 11, "the token isn't a commander");
    run(&mut d, P1, "Test Steal", &at(chief));
    assert_eq!(worth(&mut d, P0, "Test Probe", &[]), 11, "stolen, still yours");
    assert_eq!(worth(&mut d, P1, "Test Probe", &[]), 1, "and not the thief's");
    for how in ["Test Put", "Test Tuck", "Test Kill"] {
        let mut d = build();
        idle(&mut d);
        let chief = named(&d, "Test Chief");
        run(&mut d, P0, how, &at(chief));
        assert_eq!(worth(&mut d, P0, "Test Probe", &[]), 10, "{how}");
    }
}

/// Emblems by name and by player; an emblem of another name or another player's isn't counted.
/// CR: 114.1, 114.2
#[test]
fn emblems_by_player_and_name() {
    let src = format!(
        "{}\n{}",
        r#"(card "Test Badge" (cost {0}) (types instant)
  (spell (create-emblem (emblem "Test Mark" (static (affect (permanents (name "None")) (modify-pt 1 1)))))))
(card "Test Other" (cost {0}) (types instant)
  (spell (create-emblem (emblem "Test Sign" (static (affect (permanents (name "None")) (modify-pt 1 1)))))))"#,
        probe("(+ (* 10 (count (emblems (players) \"Test Mark\"))) (count (emblems you \"Test Mark\")))")
    );
    let mut d = start(
        &src,
        vec![
            hand(&["Test Badge", "Test Badge", "Test Other", "Test Probe", "Test Probe"]),
            hand(&["Test Badge", "Test Probe"]),
            Spec::default(),
        ],
    );
    assert_eq!(worth(&mut d, P0, "Test Probe", &[]), 0, "none");
    for (p, n) in [(P0, "Test Badge"), (P0, "Test Badge"), (P0, "Test Other"), (P1, "Test Badge")] {
        run(&mut d, p, n, &[]);
    }
    assert_eq!(worth(&mut d, P0, "Test Probe", &[]), 32);
    assert_eq!(worth(&mut d, P1, "Test Probe", &[]), 31);
}

const SEER: &str = r#"(card "Test Seer" (cost {9}) (types instant)
  (spell (if (holds this foretold) (gain-life you 5) :else (gain-life you 2))) (keyword foretell (cost {9})))
(card "Test Free" (cost {0}) (types instant) (spell (for-each c (objects exile foretold) (play-free c))))
(card "Test Banish" (cost {0}) (types instant) (spell (move (cards-in you hand (name "Test Seer")) :to exile)))
(card "Test Hide" (cost {0}) (types instant)
  (spell (move (cards-in you hand (name "Test Seer")) :to exile :face-down)))"#;

/// A foretold card in exile, and the spell it is when cast for free the same turn; a card merely
/// exiled, face down or not, isn't foretold.
/// CR: 702.143c
#[test]
fn foretold_cards_and_spells() {
    let src =
        format!("{SEER}\n{}", probe("(+ (* 10 (count (objects exile foretold))) (count (objects any foretold)))"));
    for (how, expect) in [("Test Banish", 0), ("Test Hide", 0), ("", 11)] {
        let mut d = start(
            &src,
            vec![
                side(&["Plains", "Plains"], &["Test Seer", "Test Free", "Test Probe", "Test Banish", "Test Hide"]),
                Spec::default(),
            ],
        );
        if how.is_empty() {
            let card = d.find(P0, "Test Seer", false);
            d.activate(card);
            d.pay(vec![]);
        } else {
            run(&mut d, P0, how, &[]);
        }
        assert_eq!(worth(&mut d, P0, "Test Probe", &[]), expect, "{how}");
        if how.is_empty() {
            let before = d.game.life(P0);
            d.cast(P0, "Test Free", &[], vec![]);
            for _ in 0..20 {
                match d.pending() {
                    DecisionKind::YesNo { .. } => d.answer(Response::Bool(true)),
                    DecisionKind::Priority if d.game.stack_len() == 0 => break,
                    DecisionKind::Priority => d.answer(Response::Pass),
                    _ => {
                        let l = legal(&d);
                        d.answer(l[0].clone());
                    }
                }
            }
            assert_eq!(d.game.life(P0) - before, 5, "cast without paying its foretell cost, it was foretold");
        }
    }
}

// ---------------------------------------------------------------------------------------------
// players

/// The defending players: each opponent of the active player, whoever asks; one with attack left;
/// not a player who left.
/// CR: 506.2, 802.2, 803.1a, 800.4a
#[test]
fn defending_players() {
    let src =
        r#"(card "Test Probe" (cost {0}) (types instant) (spell (for-each q (defending-players) (lose-life q 1))))"#;
    let lives = |d: &Driver| (d.game.life(P0), d.game.life(P1), d.game.life(P2));
    let sides = || vec![hand(&["Test Probe"]), hand(&["Test Probe"]), hand(&["Test Probe"])];
    let mut d = start(src, sides());
    run(&mut d, P1, "Test Probe", &[]);
    assert_eq!(lives(&d), (20, 19, 19), "P1 asks in P0's turn");
    turn(&mut d, 2);
    run(&mut d, P0, "Test Probe", &[]);
    assert_eq!(lives(&d), (19, 19, 18), "P0 asks in P1's turn");
    let mut d = start(src, sides());
    d.game.concede(P1).unwrap();
    run(&mut d, P0, "Test Probe", &[]);
    assert_eq!((d.game.life(P0), d.game.life(P2)), (20, 19));
    for (o, expect) in [(AttackOption::Left, (20, 19, 20)), (AttackOption::Right, (20, 20, 19))] {
        let opts = Options { scenario: true, attack: o, ..Options::default() };
        let mut d = tcg_harness::scenario_with_n(cards(src), sides(), opts);
        run(&mut d, P0, "Test Probe", &[]);
        assert_eq!(lives(&d), expect);
    }
}

/// Players who left aren't players, opponents, or part of a sum or a maximum over them.
/// CR: 102.2, 800.4a
#[test]
fn players_who_left_are_not_counted() {
    let src = probe(
        "(+ (* 1000 (count (players))) (+ (* 100 (count (opponents))) (+ (sum-over p (players) (life p)) \
         (max-over p (players) (life p)))))",
    );
    let mut d = start(&src, vec![hand(&["Test Probe"]), Spec::default(), Spec::default()]);
    d.game.concede(P1).unwrap();
    assert_eq!(worth(&mut d, P0, "Test Probe", &[]), 2000 + 100 + 40 + 20);
}

/// Whether a life total can change, for each player by the rules on that player.
/// CR: 119.7, 119.8, 701.12a
#[test]
fn life_can_change_and_become() {
    let fix = r#"(card "Test Anchor" (cost {0}) (types enchantment) (static (affect you (life-cant-change))))
(card "Test Wilt" (cost {0}) (types enchantment) (static (affect you (cant-gain-life))))"#;
    for (expr, lock, expect) in [
        ("(life-can-change p)", "Test Anchor", 2),
        ("(life-can-change p)", "Test Wilt", 3),
        ("(life-can-become p 20)", "Test Anchor", 3),
        ("(life-can-become p 21)", "Test Anchor", 2),
        ("(life-can-become p 19)", "Test Anchor", 2),
        ("(life-can-become p 21)", "Test Wilt", 2),
        ("(life-can-become p 19)", "Test Wilt", 3),
    ] {
        let src =
            format!("{fix}\n{}", probe(&format!("(sum-over p (players) (count (when {expr} (spells (is this)))))")));
        let mut d = start(&src, vec![hand(&["Test Probe"]), side(&[lock], &[]), Spec::default()]);
        assert_eq!(worth(&mut d, P0, "Test Probe", &[]), expect, "{expr} {lock}");
    }
}

// ---------------------------------------------------------------------------------------------
// sums, maxima, sets

/// `max-over`: all values negative, an empty set, and nested in a sum whose name its set reads.
/// CR: 107.1b, 107.1c
#[test]
fn max_over_and_sum_over() {
    for (expr, expect) in [
        ("(+ 10 (max-over c (permanents creature) (- 0 (toughness c))))", 8),
        ("(+ 10 (max-over _ (permanents planeswalker) 5))", 10),
        ("(sum-over _ (permanents planeswalker) 5)", 0),
        // P0: 4, P1: 2, P2: none.
        ("(sum-over p (players) (max-over c (permanents (and creature (controlled-by p))) (toughness c)))", 6),
        ("(max-over p (opponents) (count (permanents (and creature (controlled-by p)))))", 1),
        // A union counts an object once.
        ("(sum-over c (union (permanents creature) (permanents (name \"Test Ox\"))) (toughness c))", 8),
        ("(+ 10 (sum-over c (permanents (name \"Test Ox\")) (- 0 (toughness c))))", 6),
        ("(count (except (players) (opponents)))", 1),
    ] {
        let mut d = start(
            &probe(expr),
            vec![side(&["Test Bear", "Test Ox"], &["Test Probe"]), side(&["Test Bear"], &[]), Spec::default()],
        );
        assert_eq!(worth(&mut d, P0, "Test Probe", &[]), expect, "{expr}");
    }
}

/// A cost times a number keeps its {C} symbols: cumulative upkeep {C} asks {C}{C} at two age
/// counters, which one Wastes can't pay.
/// CR: 702.24a, 107.4c
#[test]
fn mana_times_colorless() {
    let src = r#"(card "Test Waste" (cost {0}) (types land) (activated (cost (tap)) (add-mana you {C})))
(card "Test Glacier" (cost {0}) (types enchantment) (keyword cumulative-upkeep {C}))"#;
    for (lands, survives) in [(1, false), (2, true)] {
        let mut b = vec!["Test Waste"; lands];
        b.extend(["Plains", "Plains", "Plains"]);
        let mut d = start(src, vec![side(&b, &["Test Glacier"]), Spec::default()]);
        run(&mut d, P0, "Test Glacier", &[]);
        for _ in 0..3000 {
            if d.game.turn_number() >= 6 {
                break;
            }
            let l = legal(&d);
            let r = match d.pending() {
                DecisionKind::YesNo { .. } => Response::Bool(l.contains(&Response::Bool(true))),
                DecisionKind::Priority => Response::Pass,
                _ => l
                    .iter()
                    .find(|r| matches!(r, Response::PayPart(_) | Response::Spend(_)))
                    .or_else(|| l.iter().find(|r| matches!(r, Response::ActivateMana { .. })))
                    .cloned()
                    .unwrap_or_else(|| l[0].clone()),
            };
            d.answer(r);
        }
        let here = d.game.battlefield().iter().any(|&o| d.game.chars(o).is_some_and(|c| c.name == "Test Glacier"));
        assert_eq!(here, survives, "{lands} colorless lands on turn 5 ({{C}}{{C}})");
    }
}

/// Unlocked doors: none on a Room that entered without being cast, one per unlocked half.
/// CR: 709.5c, 709.5d, 709.5j
#[test]
fn unlocked_doors() {
    let src = format!(
        "{}\n{}",
        r#"(card "Test Attic // Test Cellar"
  (half "Test Attic" (cost {0}) (types enchantment) (subtypes room))
  (half "Test Cellar" (cost {0}) (types enchantment) (subtypes room)))"#,
        probe("(unlocked-doors (permanents (controlled-by you)))")
    );
    let room = "Test Attic // Test Cellar";
    let mut d =
        start(&src, vec![side(&[room, "Test Bear"], &["Test Probe", "Test Probe", "Test Probe"]), side(&[room], &[])]);
    assert_eq!(worth(&mut d, P0, "Test Probe", &[]), 0);
    for (half, expect) in [(1u8, 1), (0, 2)] {
        let r = legal(&d)
            .into_iter()
            .find(|r| matches!(r, Response::UnlockDoor { half: h, .. } if *h == half))
            .expect("a locked door");
        d.answer(r);
        d.pay(vec![]);
        idle(&mut d);
        assert_eq!(worth(&mut d, P0, "Test Probe", &[]), expect);
    }
}

// ---------------------------------------------------------------------------------------------
// predicates

/// Came under your control since your last upkeep: a creature there from the start doesn't; one
/// cast this turn does; one stolen does for the thief, and, returned as the turn ends, for its
/// first controller during their next upkeep (their last is the one before), not after it.
/// CR: 702.30a
#[test]
fn came_under_control_since_last_upkeep() {
    let src = count("(and creature (came-under-control-since-last-upkeep you))");
    let mut d = start(
        &src,
        vec![
            side(&["Test Ox"], &["Test Probe", "Test Probe", "Test Bear", "Test Token"]),
            hand(&["Test Borrow", "Test Probe"]),
        ],
    );
    run(&mut d, P0, "Test Bear", &[]);
    run(&mut d, P0, "Test Token", &[]);
    assert_eq!(worth(&mut d, P0, "Test Probe", &[]), 2, "the Bear and the token, not the Ox");
    turn(&mut d, 2);
    let ox = named(&d, "Test Ox");
    run(&mut d, P1, "Test Borrow", &at(ox));
    assert_eq!(worth(&mut d, P1, "Test Probe", &[]), 1, "P1's last upkeep is this turn's");
    // Turn 3, P0's upkeep: since turn 1's upkeep the Ox (returned), the Bear and the token came.
    d.pass_until(|g| g.turn_number() == 3 && g.step() == Some(Step::Upkeep) && g.pending().is_some());
    assert_eq!(worth(&mut d, P0, "Test Probe", &[]), 3);
}

/// The same read after the upkeep: nothing came since.
/// CR: 702.30a
#[test]
fn came_under_control_after_the_next_upkeep() {
    let src = count("(and creature (came-under-control-since-last-upkeep you))");
    let mut d = start(&src, vec![hand(&["Test Probe", "Test Bear"]), side(&["Test Ox"], &["Test Borrow"])]);
    run(&mut d, P0, "Test Bear", &[]);
    turn(&mut d, 3);
    assert_eq!(worth(&mut d, P0, "Test Probe", &[]), 0);
}

/// A color in common with a target: none with a colorless one, any of a two-color one's.
/// CR: 105.2, 105.2c
#[test]
fn shares_color_with_a_target() {
    let src = format!(
        "{DUO}\n{}",
        r#"(card "Test Probe" (cost {0}) (types instant)
  (spell (target t (permanents creature)) (gain-life you (count (permanents (and creature (shares-color-with t)))))))"#
    );
    for (t, expect) in [("Test Golem", 0), ("Test Bear", 2), ("Test Duo", 3)] {
        let mut d = start(
            &src,
            vec![side(&["Test Bear", "Test Ox", "Test Golem", "Test Duo"], &["Test Probe"]), Spec::default()],
        );
        let o = named(&d, t);
        assert_eq!(worth(&mut d, P0, "Test Probe", &at(o)), expect, "{t}");
    }
}

const HERALDS: &str = r#"(card "Test Advisor" (cost {0}) (types creature) (subtypes advisor) (pt 1 1))
(card "Test Shifter" (cost {0}) (types creature) (pt 1 1) (keyword changeling))"#;

/// A chosen creature type: a changeling has it, whichever it is, and a permanent whose choice was
/// never made has no type to match.
/// CR: 205.3m, 702.73a, 607.2d
#[test]
fn subtype_value_without_a_choice() {
    let src = format!(
        "{HERALDS}\n{}",
        r#"(card "Test Herald" (cost {0}) (types enchantment)
  (static (affect (permanents (and creature (subtype-value (chosen)))) (modify-pt 1 1))))"#
    );
    let d =
        start(&src, vec![side(&["Test Herald", "Test Advisor", "Test Shifter", "Test Bear"], &[]), Spec::default()]);
    for n in ["Test Bear", "Test Shifter", "Test Advisor"] {
        let o = named(&d, n);
        let printed = if n == "Test Bear" { 2 } else { 1 };
        assert_eq!(d.game.chars(o).unwrap().power, Some(printed), "{n}: no type was chosen");
    }
}

/// The same for a chosen permanent type.
/// CR: 110.4, 607.2d
#[test]
fn type_value_without_a_choice() {
    let src = format!(
        "{HERALDS}\n{}",
        r#"(card "Test Herald" (cost {0}) (types enchantment)
  (activated (cost {0}) (gain-life you (count (permanents (type-value (chosen)))))))"#
    );
    let mut d = start(&src, vec![side(&["Test Herald", "Test Golem", "Test Bear", "Plains"], &[]), Spec::default()]);
    let h = named(&d, "Test Herald");
    d.activate(h);
    idle(&mut d);
    assert_eq!(d.game.life(P0), 20);
}

/// The first creature type offered is chosen: the creature with it and the changeling have it.
/// CR: 205.3m, 702.73a
#[test]
fn subtype_value_of_a_choice() {
    let src = format!(
        "{HERALDS}\n{}",
        r#"(card "Test Probe" (cost {0}) (types instant)
  (spell (choose-creature-type ct :by you)
    (gain-life you (+ (* 10 (count (cards-in you graveyard (subtype-value ct)))) (count (permanents (subtype-value ct)))))))"#
    );
    let p0 = Spec {
        battlefield: vec!["Test Advisor", "Test Shifter", "Test Bear", "Plains"],
        hand: vec!["Test Probe"],
        graveyard: vec!["Test Shifter", "Test Bear"],
        ..Spec::default()
    };
    let mut d = start(&src, vec![p0, Spec::default()]);
    d.cast(P0, "Test Probe", &[], vec![]);
    d.pass_until(|g| !matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Priority)));
    let l = legal(&d);
    d.answer(l[0].clone());
    idle(&mut d);
    assert_eq!(d.game.life(P0) - 20, 12, "a changeling in the graveyard too (604.3)");
}

/// The type chosen by a permanent that has left is its last known one: for its ability still on the
/// stack, and for what its mana may be spent on.
/// CR: 608.2h, 106.6
#[test]
fn chosen_value_of_a_permanent_that_left() {
    let src = format!(
        "{HERALDS}\n{}",
        r#"(card "Test Recruit" (cost {G}) (types creature) (subtypes advisor) (pt 1 1))
(card "Test Cub" (cost {G}) (types creature) (subtypes bear) (pt 1 1))
(card "Test Herald" (cost {0}) (types enchantment)
  (static (replace (enters _ (is this)) (as-enters (choose-creature-type t :by you) (remember t))))
  (activated (cost {0} (sacrifice _ (permanents (is this))))
    (gain-life you (count (permanents (and creature (subtype-value (chosen))))))))
(card "Test Court" (cost {0}) (types enchantment)
  (static (replace (enters _ (is this)) (as-enters (choose-creature-type t :by you) (remember t))))
  (activated (cost (sacrifice _ (permanents (is this))))
    (add-mana you {G} :only (and creature (subtype-value (chosen))))))"#
    );
    let enter = |name: &'static str| {
        let p0 = Spec {
            battlefield: vec!["Test Advisor", "Test Shifter", "Runeclaw Bear"],
            hand: vec![name, "Test Recruit", "Test Cub"],
            ..Spec::default()
        };
        let mut d = start(&src, vec![p0, Spec::default()]);
        d.cast(P0, name, &[], vec![]);
        d.pass_until(|g| !matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Priority)));
        let l = legal(&d);
        d.answer(l[0].clone());
        idle(&mut d);
        d
    };
    let mut d = enter("Test Herald");
    let herald = named(&d, "Test Herald");
    d.activate(herald);
    d.pay(vec![Response::Object(herald)]);
    idle(&mut d);
    assert_eq!(d.game.life(P0), 22, "the Advisor and the changeling");

    let mut d = enter("Test Court");
    let court = named(&d, "Test Court");
    let mana = legal(&d)
        .into_iter()
        .find(|r| matches!(r, Response::ActivateMana { source, .. } if *source == court))
        .expect("its mana ability");
    d.answer(mana);
    while !matches!(d.pending(), DecisionKind::Priority) {
        let l = legal(&d);
        d.answer(l[0].clone());
    }
    let castable = |d: &Driver, n: &str| {
        let o = d.find(P0, n, false);
        legal(d).iter().any(|r| matches!(r, Response::Cast(x) if *x == o))
    };
    assert!(castable(&d, "Test Recruit"), "a creature spell of the chosen type");
    assert!(!castable(&d, "Test Cub"), "another type");
}

/// A spell that targets one creature twice targets only that creature; with a player or another
/// creature among its targets it doesn't.
/// CR: 115.9b, 115.9c
#[test]
fn targets_only() {
    let src = format!(
        "{}\n{}",
        r#"(card "Test Pair" (cost {0}) (types instant)
  (spell (target a (permanents creature)) (target b (any-target)) (tap a) (damage this 0 b)))"#,
        probe(
            "(+ (* 10 (count (spells (targets-only (name \"Test Bear\"))))) (count (spells (targets (name \"Test Bear\")))))"
        )
    );
    for (second, expect) in [("Test Bear", 11), ("Test Ox", 1), ("", 1)] {
        let mut d = start(&src, vec![side(&["Test Bear", "Test Ox"], &["Test Pair", "Test Probe"]), Spec::default()]);
        let a = named(&d, "Test Bear");
        let b = if second.is_empty() { TargetChoice::Player(P1) } else { TargetChoice::Object(named(&d, second)) };
        d.cast(P0, "Test Pair", &[TargetChoice::Object(a), b], vec![]);
        assert_eq!(worth(&mut d, P0, "Test Probe", &[]), expect, "{second}");
    }
}

/// Activated and triggered abilities on the stack: a crew ability is activated, a keyword's and a
/// delayed trigger are triggered; a spell is neither.
/// CR: 113.1c, 702.122a
#[test]
fn abilities_by_kind() {
    let src = format!(
        "{PINGER}\n{}\n{}",
        r#"(card "Test Car" (cost {0}) (types artifact) (subtypes vehicle) (pt 3 3) (keyword crew 1))
(card "Test Ghost" (cost {0}) (types creature) (pt 1 1) (keyword persist))"#,
        probe("(+ (* 10 (count (abilities activated))) (+ (count (abilities triggered)) (* 100 (count (abilities)))))")
    );
    let b = ["Test Car", "Test Pinger", "Test Ghost", "Test Bear"];
    let mut d = start(&src, vec![side(&b, &["Test Probe", "Test Kill"]), Spec::default()]);
    let car = named(&d, "Test Car");
    d.activate(car);
    for _ in 0..10 {
        if matches!(d.pending(), DecisionKind::Priority) {
            break;
        }
        let l = legal(&d);
        let r = l.iter().find(|r| matches!(r, Response::Object(_) | Response::PayPart(_))).unwrap_or(&l[0]).clone();
        d.answer(r);
    }
    assert!(d.game.stack_len() == 1, "crewing");
    let before = d.game.life(P0);
    d.cast(P0, "Test Probe", &[], vec![]);
    d.pass_until(|g| g.stack_len() == 1);
    assert_eq!(d.game.life(P0) - before, 110, "crew");
    let mut d = start(&src, vec![side(&b, &["Test Probe", "Test Kill"]), Spec::default()]);
    let ghost = named(&d, "Test Ghost");
    d.cast(P0, "Test Kill", &at(ghost), vec![]);
    d.pass_until(|g| g.stack_len() == 1 && !g.battlefield().contains(&ghost));
    prio(&mut d, P0);
    let before = d.game.life(P0);
    d.cast(P0, "Test Probe", &[], vec![]);
    d.pass_until(|g| g.stack_len() == 1);
    assert_eq!(d.game.life(P0) - before, 101, "persist");
}

/// A party counts a changeling once, a noncreature Cleric not at all, and each player's creatures
/// for that player.
/// CR: 700.8, 700.8b
#[test]
fn party_size() {
    let src = format!(
        "{HERALDS}\n{}\n{}",
        r#"(card "Test Cleric" (cost {0}) (types creature) (subtypes cleric) (pt 1 1))
(card "Test Multi" (cost {0}) (types creature) (subtypes cleric wizard) (pt 1 1))
(card "Test Relic" (cost {0}) (types enchantment) (subtypes cleric))"#,
        probe("(+ (* 10 (party-size (players))) (party-size you))")
    );
    for (mine, theirs, expect) in [
        (vec!["Test Shifter"], vec![], 11),
        (vec!["Test Cleric", "Test Cleric"], vec![], 11),
        (vec!["Test Multi", "Test Cleric"], vec!["Test Multi"], 32),
        (vec!["Test Cleric", "Test Multi", "Test Shifter", "Test Shifter", "Test Shifter"], vec![], 44),
        (vec![], vec!["Test Cleric"], 10),
    ] {
        let mut m = mine.clone();
        m.push("Test Bear");
        let mut d = start(&src, vec![side(&m, &["Test Probe"]), side(&theirs, &[])]);
        assert_eq!(worth(&mut d, P0, "Test Probe", &[]), expect, "{mine:?} {theirs:?}");
    }
}

/// The life gained by a spell "{X}{W}: gain EXPR life" cast with X = 2 and by its copy.
fn meter_and_copy(expr: &str) -> i64 {
    let src = format!(
        r#"(card "Test Meter" (cost {{X}}{{W}}) (types instant) (spell (gain-life you {expr})))
(card "Test Fork" (cost {{0}}) (types instant) (spell (target s (spells any)) (copy-spell s)))"#
    );
    let mut d = start(&src, vec![side(&["Plains"; 3], &["Test Meter", "Test Fork"]), Spec::default()]);
    let m = d.find(P0, "Test Meter", false);
    d.answer(Response::Cast(m));
    d.answer(Response::Number(2));
    d.pay(vec![]);
    let spell = d.game.stack_top().unwrap();
    run(&mut d, P0, "Test Fork", &at(spell));
    d.game.life(P0) - 20
}

/// A copy has the original's X.
/// CR: 707.10, 107.3
#[test]
fn x_of_a_copy() {
    assert_eq!(meter_and_copy("x"), 4);
}

/// No mana was spent on a copy, which wasn't cast.
/// CR: 707.10, 601.2h
#[test]
fn mana_spent_on_a_copy() {
    assert_eq!(meter_and_copy("(mana-spent this)"), 3);
}

const WALKER: &str = r#"(card "Test Walker" (cost {0}) (types planeswalker) (loyalty 5))"#;

/// P0's Bear attacks P1's planeswalker; `how` is cast on it. Whether the planeswalker is still an
/// attack target, and whether it lost loyalty.
fn attacked_planeswalker(how: &str) -> (i64, bool) {
    let src = format!(
        "{WALKER}\n{}",
        probe("(sum-over a (permanents attacking) (count (permanents (is (attack-target a)))))")
    );
    let mut d = start(
        &src,
        vec![
            side(&["Test Bear"], &["Test Probe", "Test Kill", "Test Steal", "Test Stone"]),
            side(&["Test Walker"], &[]),
        ],
    );
    let (bear, w) = (named(&d, "Test Bear"), named(&d, "Test Walker"));
    to_attackers(&mut d);
    d.answer(Response::AttackPlaneswalker { attacker: bear, planeswalker: w });
    done(&mut d);
    if !how.is_empty() {
        run(&mut d, P0, how, &at(w));
    }
    let n = worth(&mut d, P0, "Test Probe", &[]);
    d.pass_until(|g| g.step() == Some(Step::EndOfCombat));
    assert_eq!(d.game.life(P1), 20);
    let v = d.game.view(Audience::Omniscient);
    let loyalty = v.battlefield.iter().find(|o| o.id == w).and_then(|o| o.counters.iter().find(|c| c.0 == "loyalty"));
    (n, loyalty.is_some_and(|c| c.1 < 5))
}

/// A creature attacks a planeswalker until the planeswalker leaves the battlefield.
/// CR: 506.4, 506.4c, 508.1b
#[test]
fn attack_target_planeswalker_that_died() {
    assert_eq!(attacked_planeswalker(""), (1, true));
    assert_eq!(attacked_planeswalker("Test Kill"), (0, false));
}

/// A planeswalker whose controller changed is removed from combat: it isn't attacked any more.
/// CR: 506.4, 506.4c
#[test]
fn attack_target_planeswalker_that_changed_controller() {
    assert_eq!(attacked_planeswalker("Test Steal"), (0, false));
}

/// So is one that stops being a planeswalker.
/// CR: 506.4, 506.4c
#[test]
fn attack_target_no_longer_a_planeswalker() {
    assert_eq!(attacked_planeswalker("Test Stone"), (0, false));
}

/// Storm's count: the other spells cast before it, by any player, a countered one included; not
/// copies, nor the spells cast after it.
/// CR: 702.40a
#[test]
fn cast_before() {
    let src = format!(
        "{}\n{}",
        r#"(card "Test Late" (cost {0}) (types instant) (spell (gain-life you (* 100 (cast-before this)))))
(card "Test Fork" (cost {0}) (types instant) (spell (target s (spells any)) (copy-spell s)))"#,
        probe("(cast-before this)")
    );
    let mut d = start(
        &src,
        vec![hand(&["Test Bear", "Test Fork", "Test Probe", "Test Late"]), hand(&["Test Counter", "Test Token"])],
    );
    d.cast(P0, "Test Bear", &[], vec![]);
    let bear = d.game.stack_top().unwrap();
    run(&mut d, P1, "Test Counter", &at(bear));
    // The third spell: two cast before it. In response, two more and a copy of the Probe.
    d.cast(P0, "Test Probe", &[], vec![]);
    let pr = d.game.stack_top().unwrap();
    d.cast(P0, "Test Fork", &at(pr), vec![]);
    run(&mut d, P1, "Test Token", &[]);
    assert_eq!(d.game.life(P0) - 20, 2, "the copy wasn't cast: 0 before it");
    assert_eq!(worth(&mut d, P0, "Test Late", &[]), 500, "Bear, Counter, Probe, Fork, Token");
}

/// Drawn this turn: the card in hand; not a card put into hand, nor the same card once it left
/// and came back (a new object).
/// CR: 400.7, 121.1
#[test]
fn drawn_this_turn() {
    let src = format!(
        "{}\n{}",
        r#"(card "Test Draw" (cost {0}) (types instant) (spell (draw you 1)))
(card "Test Take" (cost {0}) (types instant) (spell (move (top-of-library you 1) :to hand)))
(card "Test Cycle" (cost {0}) (types instant)
  (spell (move (cards-in you hand creature) :to library) (move (cards-in you library creature) :to hand)))"#,
        probe("(count (cards-in you hand drawn-this-turn))")
    );
    let p0 = Spec {
        hand: vec!["Test Draw", "Test Take", "Test Cycle", "Test Probe", "Test Probe", "Test Probe"],
        library: Some(vec!["Plains", "Test Ox", "Test Bear"]),
        ..Spec::default()
    };
    let mut d = start(&src, vec![p0, Spec::default()]);
    run(&mut d, P0, "Test Draw", &[]);
    assert_eq!(worth(&mut d, P0, "Test Probe", &[]), 1);
    run(&mut d, P0, "Test Take", &[]);
    assert_eq!(worth(&mut d, P0, "Test Probe", &[]), 1);
    run(&mut d, P0, "Test Cycle", &[]);
    assert_eq!(worth(&mut d, P0, "Test Probe", &[]), 0);
}

/// Life lost this turn: damage and paid life, not damage from a source with infect, which is
/// still damage dealt; not the previous turn's.
/// CR: 119.3, 120.3a, 120.3b, 702.90b
#[test]
fn life_lost_and_damage_this_turn() {
    let src = format!(
        "{}\n{}",
        r#"(card "Test Blight" (cost {0}) (types artifact creature) (pt 1 1) (keyword infect)
  (activated (cost {0}) (target p (players)) (damage this 2 p)))
(card "Test Drain" (cost {0}) (types instant) (spell (lose-life you 4)))"#,
        probe("(+ (* 10 (life-lost-this-turn you)) (count (when (dealt-damage-this-turn you) (spells (is this)))))")
    );
    let probes = ["Test Probe", "Test Probe", "Test Probe", "Test Drain"];
    let mut d = start(&src, vec![side(&["Test Blight"], &probes), hand(&["Test Bolt"])]);
    assert_eq!(worth(&mut d, P0, "Test Probe", &[]), 0);
    let b = named(&d, "Test Blight");
    d.activate(b);
    d.answer(Response::Target(TargetChoice::Player(P0)));
    idle(&mut d);
    assert_eq!(worth(&mut d, P0, "Test Probe", &[]), 1, "infect: damage, no life lost");
    run(&mut d, P0, "Test Drain", &[]);
    run(&mut d, P1, "Test Bolt", &[TargetChoice::Player(P0)]);
    assert_eq!(d.game.life(P0), 14);
    assert_eq!(worth(&mut d, P0, "Test Probe", &[]), 71);
}

/// "A creature dealt damage by this creature this turn dies": also when both die at once; a
/// creature this dealt 0 damage wasn't dealt damage.
/// CR: 603.10a, 120.8
#[test]
fn dealt_damage_by_when_both_die() {
    for (pt, expect) in [("2 2", 1), ("0 2", 0)] {
        let src = format!(
            r#"(card "Test Vamp" (cost {{0}}) (types creature) (pt {pt})
  (triggered (dies _ (and creature other (dealt-damage-by this))) (gain-life you 1)))
(card "Test Fight" (cost {{0}}) (types instant)
  (spell (target a (permanents (name "Test Vamp"))) (target b (permanents (name "Test Bear"))) (fight a b)))
(card "Test Wrath" (cost {{0}}) (types instant) (spell (destroy (permanents creature))))"#
        );
        let mut d = start(&src, vec![side(&["Test Vamp"], &["Test Fight", "Test Wrath"]), side(&["Test Bear"], &[])]);
        let (a, b) = (named(&d, "Test Vamp"), named(&d, "Test Bear"));
        run(&mut d, P0, "Test Fight", &[TargetChoice::Object(a), TargetChoice::Object(b)]);
        run(&mut d, P0, "Test Wrath", &[]);
        assert_eq!(d.game.life(P0) - 20, expect, "{pt}");
    }
}

/// Damaged this turn: not for 0 damage or prevented damage, and not the new object after it left
/// and returned.
/// CR: 120.8, 400.7, 615.1
#[test]
fn damaged_this_turn() {
    let src = format!(
        "{}\n{}",
        r#"(card "Test Nothing" (cost {0}) (types instant) (spell (target t (permanents creature)) (damage this 0 t)))
(card "Test Flicker" (cost {0}) (types instant)
  (spell (target t (permanents creature)) (as e (move t :to exile)) (move e :to battlefield)))
(card "Test Shield" (cost {0}) (types enchantment)
  (static (prevent (dealt-damage :to-object (_ (name "Test Bear"))))))"#,
        count("(and creature damaged-this-turn)")
    );
    let h = ["Test Nothing", "Test Flicker", "Test Bolt", "Test Bolt", "Test Probe", "Test Probe", "Test Probe"];
    let mut d = start(&src, vec![side(&["Test Ox", "Test Bear", "Test Shield"], &h), Spec::default()]);
    let (ox, bear) = (named(&d, "Test Ox"), named(&d, "Test Bear"));
    run(&mut d, P0, "Test Nothing", &at(ox));
    run(&mut d, P0, "Test Bolt", &at(bear));
    assert_eq!(worth(&mut d, P0, "Test Probe", &[]), 0, "0 damage; prevented damage");
    run(&mut d, P0, "Test Bolt", &at(ox));
    assert_eq!(worth(&mut d, P0, "Test Probe", &[]), 1);
    run(&mut d, P0, "Test Flicker", &at(ox));
    assert_eq!(worth(&mut d, P0, "Test Probe", &[]), 0, "a new object");
}

/// A card put into the graveyard this turn: `:from` and `:discarded` tell how, and a card put
/// there on an earlier turn isn't one.
/// CR: 400.7, 701.9a
#[test]
fn arrived_this_turn_options() {
    let src = format!(
        "{}\n{}",
        r#"(card "Test Dump" (cost {0}) (types instant)
  (spell (discard (cards-in you hand creature)) (mill you 2) (destroy (permanents creature))))"#,
        probe(
            "(+ (* 100 (count (cards-in you graveyard (arrived-this-turn :discarded)))) \
             (+ (* 10 (count (cards-in you graveyard (arrived-this-turn :from library)))) \
                (count (cards-in you graveyard (and creature (arrived-this-turn))))))"
        )
    );
    let p0 = || Spec {
        battlefield: vec!["Test Ox"],
        hand: vec!["Test Dump", "Test Bear", "Test Probe"],
        graveyard: vec!["Test Bear"],
        ..Spec::default()
    };
    let mut d = start(&src, vec![p0(), Spec::default()]);
    run(&mut d, P0, "Test Dump", &[]);
    assert_eq!(worth(&mut d, P0, "Test Probe", &[]), 100 + 20 + 2);
    let mut d = start(&src, vec![p0(), Spec::default()]);
    run(&mut d, P0, "Test Dump", &[]);
    turn(&mut d, 2);
    assert_eq!(worth(&mut d, P0, "Test Probe", &[]), 0);
}

/// Power and toughness: an object without one never matches; negative values compare as such;
/// a noncreature Vehicle has its printed ones.
/// CR: 208.1, 208.3, 301.7b, 107.1b
#[test]
fn power_predicate() {
    let src = format!(
        "{DUO}\n{}\n{}",
        r#"(card "Test Car" (cost {0}) (types artifact) (subtypes vehicle) (pt 3 3) (keyword crew 1))"#,
        probe("(+ (* 10 (count (permanents (power <= 0)))) (count (permanents (power >= 3))))")
    );
    let mut d =
        start(&src, vec![side(&["Test Weak", "Plains", "Test Car", "Test Bear"], &["Test Probe"]), Spec::default()]);
    assert_eq!(worth(&mut d, P0, "Test Probe", &[]), 11);
}

/// Colors: colorless, monocolored and multicolored, devotion's hybrid and Phyrexian symbols, and
/// a stolen permanent's devotion.
/// CR: 105.2, 700.5, 107.4e, 107.4f
#[test]
fn colors_and_devotion() {
    let src = format!(
        "{DUO}\n{}\n{}",
        r#"(card "Test Mix" (cost {1}{W/U}{2/U}{B}) (types enchantment))
(card "Test Pact" (cost {W/P}) (types enchantment))"#,
        probe(
            "(+ (* 10000 (devotion you white)) (+ (* 1000 (devotion you white blue)) \
             (+ (* 100 (count (permanents colorless))) (+ (* 10 (count (permanents monocolored))) \
                (count (permanents multicolored))))))"
        )
    );
    let mut d = start(
        &src,
        vec![
            side(
                &["Test Duo", "Test Bear", "Test Golem", "Plains"],
                &["Test Probe", "Test Probe", "Test Steal", "Test Steal"],
            ),
            side(&["Test Mix", "Test Pact"], &[]),
        ],
    );
    assert_eq!(worth(&mut d, P0, "Test Probe", &[]), 222, "P1's devotion isn't yours");
    let mix = named(&d, "Test Mix");
    run(&mut d, P0, "Test Steal", &at(mix));
    let pact = named(&d, "Test Pact");
    run(&mut d, P0, "Test Steal", &at(pact));
    assert_eq!(worth(&mut d, P0, "Test Probe", &[]), 20_000 + 3000 + 222);
}

/// The controller and owner of a stolen creature that died under the thief's control.
/// CR: 608.2h, 108.3, 110.2
#[test]
fn controller_and_owner_of_a_dead_stolen_creature() {
    let src = r#"(card "Test Edict" (cost {0}) (types instant)
  (spell (target t (permanents any)) (destroy t) (lose-life (controller-of t) 1) (lose-life (owner-of t) 2)))"#;
    let mut d = start(src, vec![hand(&["Test Edict"]), hand(&["Test Steal"]), side(&["Test Bear"], &[])]);
    let bear = named(&d, "Test Bear");
    run(&mut d, P1, "Test Steal", &at(bear));
    run(&mut d, P0, "Test Edict", &at(bear));
    assert_eq!((d.game.life(P0), d.game.life(P1), d.game.life(P2)), (20, 19, 18));
}

/// `holds` is false for an object that left, even if the card it became matches; `was` reads it
/// as it last existed.
/// CR: 400.7, 608.2h
#[test]
fn holds_and_was() {
    let src = r#"(card "Test Probe" (cost {0}) (types instant)
  (spell (target t (permanents any)) (destroy t)
    (if (holds t creature) (gain-life you 100)) (if (not (holds t creature)) (gain-life you 10))
    (if (was t (and creature (controlled-by you))) (gain-life you 1))))"#;
    let mut d = start(src, vec![hand(&["Test Probe", "Test Steal"]), side(&["Test Bear"], &[])]);
    let bear = named(&d, "Test Bear");
    run(&mut d, P0, "Test Steal", &at(bear));
    assert_eq!(worth(&mut d, P0, "Test Probe", &at(bear)), 11);
}

/// Your turn, the active player and the step, as another player's spell reads them.
/// CR: 102.1, 109.5, 500.1
#[test]
fn turn_and_step_conditions() {
    let src = ask("(and (not (your-turn)) (during precombat-main) (exists (except (active-player) you)))");
    let mut d = start(&src, vec![hand(&["Test Probe"]), hand(&["Test Probe"])]);
    assert_eq!(worth(&mut d, P0, "Test Probe", &[]), 0);
    assert_eq!(worth(&mut d, P1, "Test Probe", &[]), 1);
}
