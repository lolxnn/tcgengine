//! Form tests: the verbs of the card language (docs/language-reference.md, "Verbs") and the verbs
//! and keywords of the prelude, each tried on the objects that make it go wrong: gone, phased out,
//! tokens, copies, under another player's control, several at once.

use tcg_harness::{Driver, P0, P1, P2, Spec};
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

/// Players start with only the cards given (no opening hands); libraries are 30 Plains.
fn game(src: &str, sides: Vec<Spec>) -> Driver {
    let options = Options { scenario: true, ..Options::default() };
    tcg_harness::scenario_with_n(cards(&format!("{HELPERS}\n{src}")), sides, options)
}

/// Cards several tests use.
const HELPERS: &str = r#"
(card "Test Bear" (cost {0}) (types creature) (subtypes bear) (pt 2 2))
(card "Test Wall" (cost {0}) (types creature) (subtypes wall) (pt 0 7))
(card "Test Relic" (cost {0}) (types artifact))
(card "Test Kill" (cost {0}) (types instant) (spell (target t (permanents)) (destroy t)))
(card "Test Steal" (cost {0}) (types instant)
  (spell (target t (permanents)) (effect :forever (affect t (control you)))))
(card "Test Fade" (cost {0}) (types instant) (spell (target t (permanents)) (phase-out t)))"#;

fn settled(g: &Game) -> bool {
    g.stack_len() == 0 && g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Priority))
}

/// Someone has priority with `n` objects on the stack.
fn stacked(n: usize) -> impl FnMut(&Game) -> bool {
    move |g| g.stack_len() == n && g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Priority))
}

/// Play on until `stop`: `pick` answers what it wants to; priority is passed, payments made,
/// declarations left empty, anything else takes the first legal answer.
fn play(d: &mut Driver, mut pick: impl FnMut(&Driver) -> Option<Response>, mut stop: impl FnMut(&Game) -> bool) {
    for _ in 0..3000 {
        if d.game.pending().is_none() || stop(&d.game) {
            return;
        }
        let l = legal(d);
        let r = pick(d).unwrap_or_else(|| match d.pending() {
            DecisionKind::Priority => Response::Pass,
            DecisionKind::Declare(_) if l.contains(&Response::Done) => Response::Done,
            DecisionKind::ManaAbilities | DecisionKind::Pay { .. } => l
                .iter()
                .find(|r| matches!(r, Response::PayPart(_) | Response::Spend(_)))
                .or_else(|| {
                    l.iter().find(|r| matches!(r, Response::ActivateMana { ability: ManaAbility::Intrinsic(_), .. }))
                })
                .unwrap_or(&l[0])
                .clone(),
            _ => l[0].clone(),
        });
        d.answer(r);
    }
    panic!("never stopped");
}

fn rest(d: &mut Driver) {
    play(d, |_| None, settled);
}

/// Cast and resolve everything.
fn go(d: &mut Driver, p: PlayerId, name: &str, targets: &[ObjectId]) {
    let t: Vec<TargetChoice> = targets.iter().map(|&o| TargetChoice::Object(o)).collect();
    d.cast(p, name, &t, vec![]);
    rest(d);
}

/// Cast at a player and resolve everything.
fn go_at(d: &mut Driver, name: &str, at: PlayerId) {
    d.cast(P0, name, &[TargetChoice::Player(at)], vec![]);
    rest(d);
}

fn activate(d: &mut Driver, source: ObjectId) {
    d.activate(source);
    rest(d);
}

/// Activate, choosing `target` when asked.
fn activate_at(d: &mut Driver, source: ObjectId, target: ObjectId) {
    d.activate(source);
    let t = Response::Target(TargetChoice::Object(target));
    play(d, |d| legal(d).contains(&t).then(|| t.clone()), settled);
}

fn all_named(d: &Driver, name: &str) -> Vec<ObjectId> {
    d.game.battlefield().iter().copied().filter(|&o| d.game.chars(o).is_some_and(|c| c.name == name)).collect()
}

fn named(d: &Driver, name: &str) -> ObjectId {
    *all_named(d, name).first().unwrap_or_else(|| panic!("no {name} on the battlefield"))
}

fn on_field(d: &Driver, o: ObjectId) -> bool {
    d.game.battlefield().contains(&o)
}

fn object(d: &Driver, o: ObjectId) -> ObjectView {
    d.game.view(Audience::Omniscient).battlefield.iter().find(|x| x.id == o).cloned().expect("on the battlefield")
}

/// The first token on the battlefield that isn't one of these.
fn token(d: &Driver, but: &[ObjectId]) -> ObjectId {
    let v = d.game.view(Audience::Omniscient);
    v.battlefield.iter().find(|o| o.token && !but.contains(&o.id)).expect("a token").id
}

fn counters(d: &Driver, o: ObjectId, kind: &str) -> u32 {
    object(d, o).counters.iter().find(|c| c.0 == kind).map_or(0, |c| c.1)
}

fn player_counters(d: &Driver, p: usize, kind: &str) -> u32 {
    d.game.view(Audience::Omniscient).players[p].counters.iter().find(|c| c.0 == kind).map_or(0, |c| c.1)
}

fn pt(d: &Driver, o: ObjectId) -> (Option<i32>, Option<i32>) {
    let c = d.game.chars(o).unwrap();
    (c.power, c.toughness)
}

fn card_names(d: &Driver, objects: &[ObjectView]) -> Vec<String> {
    objects.iter().map(|o| d.game.db().get(o.card.unwrap()).unwrap().name.clone()).collect()
}

fn graveyard(d: &Driver, p: usize) -> Vec<String> {
    card_names(d, &d.game.view(Audience::Omniscient).players[p].graveyard)
}

fn exiled(d: &Driver) -> Vec<String> {
    card_names(d, &d.game.view(Audience::Omniscient).exile)
}

fn in_graveyard(d: &Driver, name: &str) -> ObjectId {
    let v = d.game.view(Audience::Omniscient);
    v.players[0].graveyard.iter().find(|o| d.game.chars(o.id).is_some_and(|c| c.name == name)).unwrap().id
}

fn hand(d: &Driver, p: usize) -> usize {
    d.game.view(Audience::Omniscient).players[p].hand.len()
}

fn side<'a>(battlefield: Vec<&'a str>, hand: Vec<&'a str>) -> Spec<'a> {
    Spec { battlefield, hand, ..Spec::default() }
}

/// Declare this attack (`Attack` or `AttackPlaneswalker`) and nothing else.
fn attack(d: &mut Driver, r: Response) {
    d.pass_until(|g| matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Declare(DeclareKind::Attackers))));
    d.answer(r);
    if legal(d).contains(&Response::Done) {
        d.answer(Response::Done);
    }
}

// ---------------------------------------------------------------------------------------------
// move

const BLINK: &str = r#"
(card "Test Blink" (cost {0}) (types sorcery)
  (spell (target t (permanents creature)) (as e (exile t)) (move e :to battlefield :under you)))
(card "Test Jailer" (cost {0}) (types creature) (pt 1 1)
  (activated (cost) (target t (permanents (subtype bear))) (exile-until t)))"#;

/// A token that has left the battlefield doesn't come back, even within one effect.
/// CR: 111.8
#[test]
fn move_exiled_token_does_not_return() {
    let src = format!(
        r#"{BLINK}
(card "Test Make" (cost {{0}}) (types sorcery)
  (spell (create-tokens 1 (token "Test Tok" (types creature) (pt 1 1)))))"#
    );
    let mut d =
        game(&src, vec![side(vec!["Test Bear"], vec!["Test Make", "Test Blink", "Test Blink"]), side(vec![], vec![])]);
    let b = named(&d, "Test Bear");
    go(&mut d, P0, "Test Blink", &[b]);
    assert_eq!(all_named(&d, "Test Bear").len(), 1, "a card does return");
    assert!(!on_field(&d, b), "as a new object");
    go(&mut d, P0, "Test Make", &[]);
    let t = named(&d, "Test Tok");
    go(&mut d, P0, "Test Blink", &[t]);
    assert!(all_named(&d, "Test Tok").is_empty(), "ceased to exist");
}

/// `as` binds what the verb moved, not what came back because of it: a blinked permanent that had
/// exiled something "until it leaves" returns alone; what it had exiled returned by itself, once,
/// under its owner's control.
/// CR: 610.3, 400.7
#[test]
fn as_binds_only_what_the_verb_moved() {
    let src = format!(
        r#"{BLINK}
(card "Test Watch" (cost {{0}}) (types enchantment)
  (triggered (enters _ (subtype bear)) (gain-life you 1)))"#
    );
    let mut d =
        game(&src, vec![side(vec!["Test Jailer", "Test Watch"], vec!["Test Blink"]), side(vec!["Test Bear"], vec![])]);
    let (j, b) = (named(&d, "Test Jailer"), named(&d, "Test Bear"));
    activate_at(&mut d, j, b);
    assert!(!on_field(&d, b), "jailed");
    go(&mut d, P0, "Test Blink", &[j]);
    assert_eq!(all_named(&d, "Test Jailer").len(), 1);
    let back = named(&d, "Test Bear");
    assert_eq!(d.game.chars(back).unwrap().controller, P1, "under its owner's control");
    assert_eq!(d.game.life(P0), 21, "the bear entered once");
}

/// The same, counted: exiling the jailer exiles one permanent.
/// CR: 610.3
#[test]
fn as_counts_only_what_the_verb_moved() {
    let src = format!(
        r#"{BLINK}
(card "Test Count" (cost {{0}}) (types sorcery)
  (spell (target t (permanents creature)) (as e (exile t)) (gain-life you (count e))))"#
    );
    let mut d = game(&src, vec![side(vec!["Test Jailer"], vec!["Test Count"]), side(vec!["Test Bear"], vec![])]);
    let (j, b) = (named(&d, "Test Jailer"), named(&d, "Test Bear"));
    activate_at(&mut d, j, b);
    go(&mut d, P0, "Test Count", &[j]);
    assert_eq!(d.game.life(P0), 21, "one permanent exiled");
}

/// `as` of a destruction replaced by exile binds the exiled card.
/// CR: 400.7, 614.6
#[test]
fn as_binds_a_replaced_move() {
    let mut d = game(
        r#"(card "Test Void" (cost {0}) (types enchantment)
  (static (replace (moves x creature :from battlefield :to graveyard) (instead (move x :to exile)))))
(card "Test Crush" (cost {0}) (types sorcery)
  (spell (target t (permanents creature)) (as e (destroy t))
    (gain-life you (count (objects exile (is e))))
    (gain-life you (* 10 (count (objects graveyard (is e)))))))"#,
        vec![side(vec!["Test Void"], vec!["Test Crush"]), side(vec!["Test Bear"], vec![])],
    );
    let b = named(&d, "Test Bear");
    go(&mut d, P0, "Test Crush", &[b]);
    assert_eq!(exiled(&d), vec!["Test Bear"]);
    assert_eq!(d.game.life(P0), 21);
}

/// An Aura an effect would attach to something undefined stays where it is: its controller doesn't
/// get to choose another host.
/// CR: 303.4i
#[test]
fn move_aura_attached_to_nothing_stays() {
    let mut d = game(
        r#"(card "Test Aura" (cost {0}) (types enchantment) (subtypes aura) (enchant creature)
  (static (affect (enchanted) (modify-pt 1 1))))
(card "Test Raise" (cost {0}) (types sorcery)
  (spell (choose h (permanents (subtype elf)) :by you)
    (move (cards-in you graveyard (subtype aura)) :to battlefield :attached-to h)))"#,
        vec![
            Spec {
                battlefield: vec!["Test Bear", "Test Wall"],
                hand: vec!["Test Raise"],
                graveyard: vec!["Test Aura"],
                ..Spec::default()
            },
            Spec::default(),
        ],
    );
    go(&mut d, P0, "Test Raise", &[]);
    assert!(all_named(&d, "Test Aura").is_empty(), "no host: it stays in the graveyard");
    assert!(graveyard(&d, 0).contains(&"Test Aura".to_string()));
}

/// An Aura an effect would attach to a creature that has just died stays where it is too; an
/// Equipment enters unattached.
/// CR: 303.4i, 301.5e
#[test]
fn move_attached_to_a_dead_creature() {
    let mut d = game(
        r#"(card "Test Aura" (cost {0}) (types enchantment) (subtypes aura) (enchant creature)
  (static (affect (enchanted) (modify-pt 1 1))))
(card "Test Sword" (cost {0}) (types artifact) (subtypes equipment)
  (static (affect (enchanted) (modify-pt 1 1))))
(card "Test Raise" (cost {0}) (types sorcery)
  (spell (target t (permanents (subtype bear)))
    (destroy t)
    (move (cards-in you graveyard (or (subtype aura) (subtype equipment))) :to battlefield :attached-to t)))"#,
        vec![
            Spec {
                battlefield: vec!["Test Bear", "Test Wall"],
                hand: vec!["Test Raise"],
                graveyard: vec!["Test Aura", "Test Sword"],
                ..Spec::default()
            },
            Spec::default(),
        ],
    );
    let b = named(&d, "Test Bear");
    go(&mut d, P0, "Test Raise", &[b]);
    assert!(all_named(&d, "Test Aura").is_empty());
    assert_eq!(object(&d, named(&d, "Test Sword")).attached, None);
    assert_eq!(pt(&d, named(&d, "Test Wall")), (Some(0), Some(7)));
}

/// Cards put onto the battlefield transformed: one that isn't double-faced stays where it is, the
/// other enters back face up, both in one move; `as` binds only the one that moved.
/// CR: 712.11a
#[test]
fn move_transformed_mixed() {
    let mut d = game(
        r#"(card "Test Day" (cost {0}) (types creature) (pt 1 1)
  (back-face "Test Night" (types creature) (colors green) (pt 4 4)))
(card "Test Turn" (cost {0}) (types sorcery)
  (spell (as e (exile (permanents creature)))
    (as b (move e :to battlefield :transformed))
    (gain-life you (count b))))"#,
        vec![side(vec!["Test Day", "Test Bear"], vec!["Test Turn"]), Spec::default()],
    );
    go(&mut d, P0, "Test Turn", &[]);
    assert_eq!(pt(&d, named(&d, "Test Night")), (Some(4), Some(4)));
    assert_eq!(exiled(&d), vec!["Test Bear"], "stays exiled");
    assert_eq!(d.game.life(P0), 21);
}

/// "Return it with N counters": each enters with them, added to by replacements as it enters; none
/// for a negative number.
/// CR: 122.6, 614.12, 107.1b
#[test]
fn move_with_counters() {
    let src = r#"(card "Test Scales" (cost {0}) (types enchantment)
  (static (replace (counters-put _ (and creature (controlled-by you)) :kind +1/+1 :amount n)
    (modify (amount (+ n 1))))))
(card "Test Raise" (cost {0}) (types sorcery)
  (spell (move (cards-in you graveyard creature) :to battlefield :with-counters +1/+1 1)))
(card "Test Raise None" (cost {0}) (types sorcery)
  (spell (move (cards-in you graveyard creature) :to battlefield :with-counters +1/+1 (- 1 3))))"#;
    for (spell, n) in [("Test Raise", 2), ("Test Raise None", 0)] {
        let mut d = game(
            src,
            vec![
                Spec {
                    battlefield: vec!["Test Scales"],
                    hand: vec![spell],
                    graveyard: vec!["Test Bear", "Test Wall"],
                    ..Spec::default()
                },
                Spec::default(),
            ],
        );
        go(&mut d, P0, spell, &[]);
        assert_eq!(counters(&d, named(&d, "Test Bear"), "+1/+1"), n, "{spell}");
        assert_eq!(counters(&d, named(&d, "Test Wall"), "+1/+1"), n, "{spell}");
    }
}

/// Put onto the battlefield attacking: in a three-player game its controller chooses for each one
/// which defending player it attacks, the same or another; it enters tapped.
/// CR: 508.4, 110.5b
#[test]
fn move_attacking_chosen_for_each() {
    let mut d = game(
        r#"(card "Test Horn" (cost {0}) (types creature) (pt 1 1)
  (triggered (attacks _ (is this)) (move (cards-in you graveyard creature) :to battlefield :attacking)))
(card "Test Ox" (cost {0}) (types creature) (pt 5 5))"#,
        vec![
            Spec { battlefield: vec!["Test Horn"], graveyard: vec!["Test Bear", "Test Ox"], ..Spec::default() },
            Spec::default(),
            Spec::default(),
        ],
    );
    let h = named(&d, "Test Horn");
    attack(&mut d, Response::Attack { attacker: h, defender: P1 });
    let mut asked = 0;
    play(
        &mut d,
        |d| match d.pending() {
            DecisionKind::Attacking { .. } => {
                asked += 1;
                assert_eq!(d.decider(), P0);
                Some(Response::Target(TargetChoice::Player(if asked == 1 { P1 } else { P2 })))
            }
            _ => None,
        },
        |g| g.step() == Some(Step::EndOfCombat),
    );
    assert_eq!(asked, 2, "one choice each");
    let mut lost = [20 - d.game.life(P1), 20 - d.game.life(P2)];
    lost.sort();
    assert!(lost == [2, 6] || lost == [3, 5], "{lost:?}: Horn and one of them at P1, the other at P2");
    assert!(object(&d, named(&d, "Test Ox")).tapped && object(&d, named(&d, "Test Bear")).tapped);
}

/// Cards of several owners put onto the battlefield attacking under their owners' control: only
/// those under the attacking player's control attack, and only they are chosen for.
/// CR: 506.3b, 508.4
#[test]
fn move_attacking_several_owners() {
    let mut d = game(
        r#"(card "Test Horn" (cost {0}) (types creature) (pt 1 1)
  (triggered (attacks _ (is this)) (move (objects graveyard creature) :to battlefield :under owner :attacking)))
(card "Test Ox" (cost {0}) (types creature) (pt 5 5))
(card "Test Elk" (cost {0}) (types creature) (pt 4 4))"#,
        vec![
            Spec { battlefield: vec!["Test Horn"], graveyard: vec!["Test Ox"], ..Spec::default() },
            Spec { graveyard: vec!["Test Elk"], ..Spec::default() },
            Spec::default(),
        ],
    );
    let h = named(&d, "Test Horn");
    attack(&mut d, Response::Attack { attacker: h, defender: P1 });
    let mut asked = 0;
    play(
        &mut d,
        |d| match d.pending() {
            DecisionKind::Attacking { .. } => {
                asked += 1;
                assert_eq!(d.decider(), P0);
                Some(Response::Target(TargetChoice::Player(P2)))
            }
            _ => None,
        },
        settled,
    );
    assert_eq!(asked, 1);
    assert!(object(&d, named(&d, "Test Ox")).attacking);
    assert_eq!(d.game.chars(named(&d, "Test Elk")).unwrap().controller, P1);
    assert!(!object(&d, named(&d, "Test Elk")).attacking);
}

// ---------------------------------------------------------------------------------------------
// several times the same object, what `as` binds, new objects

/// A verb acts once on each object, however often it was collected; two parts of one event that
/// move the same object move it once.
/// CR: 608.2c, 400.7
#[test]
fn verbs_act_on_each_object_once() {
    for (body, left) in [
        ("(as s (for-each _ (players) (yield (permanents creature)))) (as e (destroy s)) (gain-life you (count e))", 0),
        ("(as s (for-each _ (players) (yield (permanents creature)))) (put-counters s +1/+1 1)", 1),
        (
            "(as e (together (for-each _ (players) (destroy (permanents creature))) (exile (permanents creature))))
             (gain-life you (count e))",
            0,
        ),
    ] {
        let src = format!(r#"(card "Test Twice" (cost {{0}}) (types sorcery) (spell {body}))"#);
        let mut d = game(&src, vec![side(vec!["Test Bear"], vec!["Test Twice"]), Spec::default()]);
        go(&mut d, P0, "Test Twice", &[]);
        let bears = all_named(&d, "Test Bear");
        assert_eq!(bears.len(), left, "{body}");
        match bears.first() {
            Some(&b) => assert_eq!(counters(&d, b, "+1/+1"), 1, "{body}"),
            None => assert_eq!((d.game.life(P0), graveyard(&d, 0)[0].as_str()), (21, "Test Bear"), "{body}"),
        }
    }
}

/// `as` binds the damage dealt, not its results as well (life lost, gained by lifelink); the cards
/// drawn; the permanents tapped.
/// CR: 120.3, 121.1, 701.26a
#[test]
fn as_binds_what_was_done() {
    let mut d = game(
        r#"(card "Test Zap" (cost {0}) (types sorcery)
  (spell (target p (players)) (as n (damage this 3 p)) (put-counters you energy n)))
(card "Test Read" (cost {0}) (types sorcery) (spell (as ds (draw you 2)) (put-counters you energy (count ds))))
(card "Test Press" (cost {0}) (types sorcery)
  (spell (tap (permanents (subtype wall))) (as ts (tap (permanents creature))) (put-counters ts charge 1)))"#,
        vec![side(vec!["Test Bear", "Test Wall"], vec!["Test Zap", "Test Read", "Test Press"]), Spec::default()],
    );
    go_at(&mut d, "Test Zap", P1);
    assert_eq!((d.game.life(P1), player_counters(&d, 0, "energy")), (17, 3));
    go(&mut d, P0, "Test Read", &[]);
    assert_eq!(player_counters(&d, 0, "energy"), 5);
    go(&mut d, P0, "Test Press", &[]);
    assert_eq!(counters(&d, named(&d, "Test Bear"), "charge"), 1);
    assert_eq!(counters(&d, named(&d, "Test Wall"), "charge"), 0, "it was tapped already");
}

/// The new object something became is found only in a public zone.
/// CR: 400.7e, 400.7j
#[test]
fn new_object_in_a_hidden_zone() {
    for (zone, found) in [("hand", false), ("library", false), ("exile", true), ("graveyard", true)] {
        let src = format!(
            r#"(card "Test Lose" (cost {{0}}) (types sorcery)
  (spell (target t (permanents creature)) (move t :to {zone}) (move (new-object t) :to battlefield)))"#
        );
        let mut d = game(&src, vec![side(vec!["Test Bear"], vec!["Test Lose"]), Spec::default()]);
        let b = named(&d, "Test Bear");
        go(&mut d, P0, "Test Lose", &[b]);
        assert_eq!(!all_named(&d, "Test Bear").is_empty(), found, "{zone}");
    }
}

// ---------------------------------------------------------------------------------------------
// objects phased out

/// The verb is done to a creature the same effect has just phased out; it phases in on P0's next
/// turn as it was.
fn phased_out_unaffected(verb: &str) {
    let src = format!(
        r#"(card "Test Verb" (cost {{0}}) (types sorcery)
  (spell (target t (permanents creature)) (phase-out t) {verb}))
(card "Test Sword" (cost {{0}}) (types artifact) (subtypes equipment)
  (static (affect (enchanted) (modify-pt 1 1))))
(card "Test Lasting" (cost {{0}}) (types creature) (subtypes bear) (pt 2 5)
  (static :if (holds this (designated monstrous)) (affect this (modify-pt 10 10))))"#
    );
    let mut d = game(&src, vec![side(vec!["Test Lasting", "Test Sword"], vec!["Test Verb"]), Spec::default()]);
    let b = named(&d, "Test Lasting");
    go(&mut d, P0, "Test Verb", &[b]);
    assert!(!on_field(&d, b), "{verb}: phased out");
    d.pass_until(|g| g.turn_number() == 3 && g.step() == Some(Step::PrecombatMain));
    assert!(on_field(&d, b), "{verb}: phases in, the same object");
    let o = object(&d, b);
    assert_eq!((o.power, o.toughness), (Some(2), Some(5)), "{verb}");
    assert!(o.counters.is_empty(), "{verb}: {:?}", o.counters);
    assert_eq!(object(&d, named(&d, "Test Sword")).attached, None, "{verb}");
}

/// A phased-out permanent isn't destroyed.
/// CR: 702.26b
#[test]
fn phased_out_isnt_destroyed() {
    phased_out_unaffected("(destroy t)");
}

/// A phased-out permanent isn't sacrificed.
/// CR: 702.26b
#[test]
fn phased_out_isnt_sacrificed() {
    phased_out_unaffected("(sacrifice t)");
}

/// A phased-out permanent isn't returned to its owner's hand.
/// CR: 702.26b
#[test]
fn phased_out_isnt_moved() {
    phased_out_unaffected("(move t :to hand)");
}

/// A phased-out permanent isn't exiled.
/// CR: 702.26b
#[test]
fn phased_out_isnt_exiled() {
    phased_out_unaffected("(exile t)");
}

/// A phased-out permanent gets no counters.
/// CR: 702.26b
#[test]
fn phased_out_gets_no_counters() {
    phased_out_unaffected("(put-counters t +1/+1 1)");
}

/// A phased-out permanent isn't given a designation.
/// CR: 702.26b
#[test]
fn phased_out_isnt_designated() {
    phased_out_unaffected("(designate t monstrous)");
}

/// A phased-out permanent isn't turned face down.
/// CR: 702.26b
#[test]
fn phased_out_isnt_turned_face_down() {
    phased_out_unaffected("(turn-face-down t)");
}

/// An Equipment isn't attached to a phased-out creature.
/// CR: 702.26b, 701.3b
#[test]
fn phased_out_isnt_equipped() {
    phased_out_unaffected("(for-each s (permanents (subtype equipment)) (attach s t))");
}

/// A continuous effect doesn't include a phased-out permanent.
/// CR: 702.26e
#[test]
fn phased_out_isnt_in_an_effect() {
    phased_out_unaffected("(effect :forever (affect t (modify-pt 1 1)))");
}

/// Damage to a phased-out creature isn't dealt: no amount is bound.
/// CR: 702.26b, 120.1
#[test]
fn phased_out_isnt_damaged() {
    let mut d = game(
        r#"(card "Test Verb" (cost {0}) (types sorcery)
  (spell (target t (permanents creature)) (phase-out t) (as n (damage this 3 t)) (gain-life you n)))"#,
        vec![side(vec!["Test Wall"], vec!["Test Verb"]), Spec::default()],
    );
    let b = named(&d, "Test Wall");
    go(&mut d, P0, "Test Verb", &[b]);
    assert_eq!(d.game.life(P0), 20);
}

/// Counters and a designation stay on a permanent that phases out and in; it isn't a new object.
/// CR: 702.26d
#[test]
fn designation_and_counters_survive_phasing() {
    let mut d = game(
        r#"(card "Test Mark" (cost {0}) (types sorcery)
  (spell (target t (permanents creature)) (designate t monstrous 4) (put-counters t +1/+1 1)))
(card "Test Lasting" (cost {0}) (types creature) (subtypes bear) (pt 2 5)
  (static (affect this (modify-pt (designation-value this monstrous) 0))))"#,
        vec![side(vec!["Test Lasting"], vec!["Test Mark", "Test Fade"]), Spec::default()],
    );
    let b = named(&d, "Test Lasting");
    go(&mut d, P0, "Test Mark", &[b]);
    assert_eq!(pt(&d, b), (Some(7), Some(6)));
    go(&mut d, P0, "Test Fade", &[b]);
    d.pass_until(|g| g.turn_number() == 3 && g.step() == Some(Step::PrecombatMain));
    assert_eq!(pt(&d, b), (Some(7), Some(6)));
}

// ---------------------------------------------------------------------------------------------
// tokens

/// `as` binds each token made once, with a doubling effect all of them: counted, and each given
/// one counter.
/// CR: 111.1, 614.1a
#[test]
fn create_tokens_as_binds_each_once() {
    let mut d = game(
        r#"(card "Test Make" (cost {0}) (types sorcery)
  (spell (as ts (create-tokens 2 (token "Test Tok" (types creature) (pt 1 1))))
    (put-counters ts +1/+1 1)
    (gain-life you (count ts))))"#,
        vec![side(vec!["Parallel Lives"], vec!["Test Make"]), Spec::default()],
    );
    go(&mut d, P0, "Test Make", &[]);
    let ts = all_named(&d, "Test Tok");
    assert_eq!(ts.len(), 4);
    for t in ts {
        assert_eq!(counters(&d, t, "+1/+1"), 1);
    }
    assert_eq!(d.game.life(P0), 24);
}

/// A negative or zero number of tokens: none, nothing is bound, and nothing is "created".
/// CR: 107.1b, 111.1
#[test]
fn create_no_tokens() {
    let mut d = game(
        r#"(card "Test Make" (cost {0}) (types sorcery)
  (spell (target t (permanents creature))
    (as a (create-tokens (- 1 3) (token "Test Tok" (types creature) (pt 1 1))))
    (as b (create-token-copy t :count 0))
    (gain-life you (+ (count a) (count b)))))
(card "Test Watch" (cost {0}) (types enchantment) (triggered (tokens-created you) (gain-life you 5)))"#,
        vec![side(vec!["Test Watch", "Test Bear"], vec!["Test Make"]), Spec::default()],
    );
    let b = named(&d, "Test Bear");
    go(&mut d, P0, "Test Make", &[b]);
    assert_eq!(d.game.life(P0), 20);
    assert_eq!(d.game.battlefield().len(), 2);
}

/// `:under` a player each, tapped, with a power and toughness given by the effect.
/// CR: 111.2, 111.3
#[test]
fn create_tokens_under_each_opponent() {
    let mut d = game(
        r#"(card "Test Make" (cost {0}) (types sorcery)
  (spell (for-each p (opponents)
    (create-tokens 1 (token "Test Tok" (types creature) (pt 0 0)) :under p :tapped :pt ((life p) 3)))))
(card "Test Drain" (cost {0}) (types sorcery) (spell (target p (players)) (lose-life p 4)))"#,
        vec![side(vec![], vec!["Test Drain", "Test Make"]), Spec::default(), Spec::default()],
    );
    go_at(&mut d, "Test Drain", P2);
    go(&mut d, P0, "Test Make", &[]);
    let mut got: Vec<_> = all_named(&d, "Test Tok")
        .into_iter()
        .map(|t| (d.game.chars(t).unwrap().controller, pt(&d, t), object(&d, t).tapped))
        .collect();
    got.sort_by_key(|x| x.0.0);
    assert_eq!(got, vec![(P1, (Some(20), Some(3)), true), (P2, (Some(16), Some(3)), true)]);
}

/// A token put onto the battlefield attacking a player who has left the game enters, but never
/// attacks.
/// CR: 508.4a, 800.4a
#[test]
fn create_attacking_a_player_who_left() {
    let mut d = game(
        r#"(card "Test Horn" (cost {0}) (types creature) (pt 1 1)
  (triggered (attacks x (is this))
    (create-tokens 1 (token "Test Tok" (types creature) (pt 1 1)) :attacks (defending-player x))))
(card "Test Doom" (cost {0}) (types instant) (spell (target p (players)) (lose-life p 20)))"#,
        vec![side(vec!["Test Horn"], vec!["Test Doom"]), Spec::default(), Spec::default()],
    );
    let h = named(&d, "Test Horn");
    attack(&mut d, Response::Attack { attacker: h, defender: P1 });
    play(&mut d, |_| None, stacked(1));
    go_at(&mut d, "Test Doom", P1);
    let t = named(&d, "Test Tok");
    assert!(!object(&d, t).attacking, "attacks nobody");
    d.pass_until(|g| g.turn_number() > 1);
    assert_eq!(d.game.life(P2), 20);
}

/// A token put onto the battlefield attacking a planeswalker that has left the battlefield enters,
/// but never attacks.
/// CR: 508.4a
#[test]
fn create_attacking_a_planeswalker_that_left() {
    let mut d = game(
        r#"(card "Test Horn" (cost {0}) (types creature) (pt 1 1)
  (triggered (attacks x (is this))
    (let w (attack-target x))
    (destroy (permanents planeswalker))
    (create-tokens 1 (token "Test Tok" (types creature) (pt 1 1)) :attacks w)))
(card "Test Walker" (cost {0}) (types planeswalker) (loyalty 5))"#,
        vec![side(vec!["Test Horn"], vec![]), side(vec!["Test Walker"], vec![])],
    );
    let (h, w) = (named(&d, "Test Horn"), named(&d, "Test Walker"));
    attack(&mut d, Response::AttackPlaneswalker { attacker: h, planeswalker: w });
    rest(&mut d);
    assert!(all_named(&d, "Test Walker").is_empty());
    let t = named(&d, "Test Tok");
    assert!(!object(&d, t).attacking, "attacks nothing");
    d.pass_until(|g| g.turn_number() > 1);
    assert_eq!(d.game.life(P1), 20);
}

const TWIN: &str = r#"
(card "Test Twin" (cost {0}) (types sorcery) (spell (target t (permanents creature)) (create-token-copy t)))
(card "Test Reborn" (cost {0}) (types sorcery)
  (spell (target t (permanents creature)) (destroy t) (create-token-copy t)))
(card "Test Shift" (cost {0}) (types creature) (pt 0 1)
  (activated (cost) (target t (permanents (subtype bear))) (effect :forever (affect this (copy-of t)))))"#;

/// A token copy of a creature that is a copy of another: the copied values, not the card's.
/// CR: 707.2, 707.3
#[test]
fn token_copy_of_a_copy() {
    let mut d = game(TWIN, vec![side(vec!["Test Shift"], vec!["Test Twin"]), side(vec!["Test Bear"], vec![])]);
    let (s, b) = (named(&d, "Test Shift"), named(&d, "Test Bear"));
    activate_at(&mut d, s, b);
    assert_eq!(d.game.chars(s).unwrap().name, "Test Bear");
    go(&mut d, P0, "Test Twin", &[s]);
    let t = token(&d, &[]);
    assert_eq!(d.game.chars(t).unwrap().name, "Test Bear");
    assert_eq!(pt(&d, t), (Some(2), Some(2)));
}

/// A token copy of a creature that has died and was a copy of another: as it last existed.
/// CR: 707.2, 608.2h
#[test]
fn token_copy_of_a_dead_copy() {
    let mut d = game(TWIN, vec![side(vec!["Test Shift"], vec!["Test Reborn"]), side(vec!["Test Bear"], vec![])]);
    let (s, b) = (named(&d, "Test Shift"), named(&d, "Test Bear"));
    activate_at(&mut d, s, b);
    go(&mut d, P0, "Test Reborn", &[s]);
    assert_eq!(d.game.chars(token(&d, &[])).unwrap().name, "Test Bear");
}

/// A token copy of a double-faced permanent with its back face up enters with its back face up, and
/// can transform back.
/// CR: 707.8a
#[test]
fn token_copy_of_a_transformed_permanent() {
    let src = format!(
        r#"{TWIN}
(card "Test Day" (cost {{0}}) (types creature) (pt 1 1)
  (activated (cost) (transform this))
  (back-face "Test Night" (types creature) (colors green) (pt 4 4)))
(card "Test Moon" (cost {{0}}) (types sorcery) (spell (transform (permanents token))))"#
    );
    let mut d = game(&src, vec![side(vec!["Test Day"], vec!["Test Twin", "Test Moon"]), Spec::default()]);
    let s = named(&d, "Test Day");
    activate(&mut d, s);
    assert_eq!(d.game.chars(s).unwrap().name, "Test Night");
    go(&mut d, P0, "Test Twin", &[s]);
    let t = token(&d, &[]);
    assert_eq!((d.game.chars(t).unwrap().name.as_str(), pt(&d, t)), ("Test Night", (Some(4), Some(4))));
    go(&mut d, P0, "Test Moon", &[]);
    assert_eq!(d.game.chars(t).unwrap().name, "Test Day", "a double-faced token");
}

/// A token copy of a face-down permanent is a nameless, colorless 2/2 (its copiable values), not
/// the card.
/// CR: 707.2, 708.2a
#[test]
fn token_copy_of_a_face_down_permanent() {
    let src = format!("{TWIN}\n{HIDE}");
    let mut d = game(&src, vec![side(vec!["Test Wall"], vec!["Test Hide", "Test Twin"]), Spec::default()]);
    let w = named(&d, "Test Wall");
    go(&mut d, P0, "Test Hide", &[w]);
    assert_eq!((d.game.chars(w).unwrap().name.as_str(), pt(&d, w)), ("", (Some(2), Some(2))));
    go(&mut d, P0, "Test Twin", &[w]);
    let t = token(&d, &[]);
    assert_eq!((d.game.chars(t).unwrap().name.as_str(), pt(&d, t)), ("", (Some(2), Some(2))));
}

/// A token copy of a token that has died has the power and toughness it was created with.
/// CR: 707.2, 111.3, 608.2h
#[test]
fn token_copy_of_a_dead_sized_token() {
    let src = format!(
        r#"{TWIN}
(card "Test Make" (cost {{0}}) (types sorcery)
  (spell (create-tokens 1 (token "Test Tok" (types creature) (pt 0 0)) :pt (3 4))))"#
    );
    let mut d = game(&src, vec![side(vec![], vec!["Test Make", "Test Reborn"]), Spec::default()]);
    go(&mut d, P0, "Test Make", &[]);
    let t = named(&d, "Test Tok");
    go(&mut d, P0, "Test Reborn", &[t]);
    let t = all_named(&d, "Test Tok");
    assert_eq!(t.len(), 1, "the copy survives");
    assert_eq!(pt(&d, t[0]), (Some(3), Some(4)));
}

/// The exceptions of a copy are copiable: a token copy of a token copied "except it's a 5/5" is
/// 5/5 too.
/// CR: 707.9b, 707.3
#[test]
fn token_copy_of_a_token_with_exceptions() {
    let src = format!(
        r#"{TWIN}
(card "Test Big" (cost {{0}}) (types sorcery)
  (spell (target t (permanents creature)) (create-token-copy t :except ((set-base-pt 5 5)))))"#
    );
    let mut d = game(&src, vec![side(vec!["Test Bear"], vec!["Test Big", "Test Twin"]), Spec::default()]);
    let b = named(&d, "Test Bear");
    go(&mut d, P0, "Test Big", &[b]);
    let t = token(&d, &[]);
    assert_eq!(pt(&d, t), (Some(5), Some(5)));
    go(&mut d, P0, "Test Twin", &[t]);
    assert_eq!(pt(&d, token(&d, &[t])), (Some(5), Some(5)));
}

/// The same once the token with the exceptions has died: as it last existed. The exceptions of the
/// second copy apply after those of the first.
/// CR: 707.9b, 608.2h
#[test]
fn token_copy_of_a_dead_token_with_exceptions() {
    let src = format!(
        r#"{TWIN}
(card "Test Big" (cost {{0}}) (types sorcery)
  (spell (target t (permanents creature))
    (create-token-copy t :except ((set-base-pt 5 5) (add-types artifact)))))
(card "Test Redo" (cost {{0}}) (types sorcery)
  (spell (target t (permanents token)) (destroy t) (create-token-copy t :except ((set-base-pt 3 3)))))"#
    );
    let mut d = game(&src, vec![side(vec!["Test Bear"], vec!["Test Big", "Test Redo"]), Spec::default()]);
    let b = named(&d, "Test Bear");
    go(&mut d, P0, "Test Big", &[b]);
    let t = token(&d, &[]);
    go(&mut d, P0, "Test Redo", &[t]);
    let t = token(&d, &[]);
    assert_eq!(pt(&d, t), (Some(3), Some(3)));
    assert!(d.game.chars(t).unwrap().is(tcg_ir::CardType::Artifact));
}

/// A token copy copies no counters, tapped status, designations or effects; `:under` another
/// player, `:count` several.
/// CR: 707.2
#[test]
fn token_copy_copies_only_copiable_values() {
    let mut d = game(
        r#"(card "Test Dress" (cost {0}) (types sorcery)
  (spell (target t (permanents creature)) (tap t) (put-counters t +1/+1 2)
    (effect :forever (affect t (modify-pt 5 5)))
    (create-token-copy t :count 2 :under (owner-of t))))"#,
        vec![side(vec![], vec!["Test Dress"]), side(vec!["Test Bear"], vec![])],
    );
    let b = named(&d, "Test Bear");
    go(&mut d, P0, "Test Dress", &[b]);
    assert_eq!(pt(&d, b), (Some(9), Some(9)));
    let ts: Vec<_> = all_named(&d, "Test Bear").into_iter().filter(|&o| o != b).collect();
    assert_eq!(ts.len(), 2);
    for t in ts {
        let o = object(&d, t);
        assert_eq!((o.power, o.toughness, o.tapped, o.controller), (Some(2), Some(2), false, P1));
    }
}

// ---------------------------------------------------------------------------------------------
// counters

const SCALES: &str = r#"
(card "Test Scales" (cost {0}) (types enchantment)
  (static (replace (counters-put _ creature :kind +1/+1 :amount n) (modify (amount (+ n 1))))))"#;

/// One more of each kind on each permanent and player given; what wasn't given gets none, nor does
/// what has none.
/// CR: 701.34a, 122.1
#[test]
fn add_counter_of_each_kind() {
    let mut d = game(
        r#"(card "Test Setup" (cost {0}) (types sorcery)
  (spell (put-counters (permanents creature) charge 2) (put-counters (permanents (subtype bear)) -1/-1 1)
    (for-each p (opponents) (put-counters p poison 1) (put-counters p energy 3))))
(card "Test More" (cost {0}) (types sorcery)
  (spell (add-counter-of-each-kind (permanents (or artifact (subtype bear))))
    (add-counter-of-each-kind (opponents)) (add-counter-of-each-kind you)))"#,
        vec![
            side(vec!["Test Bear", "Test Wall", "Test Relic"], vec!["Test Setup", "Test More"]),
            Spec::default(),
            Spec::default(),
        ],
    );
    go(&mut d, P0, "Test Setup", &[]);
    let (b, w, r) = (named(&d, "Test Bear"), named(&d, "Test Wall"), named(&d, "Test Relic"));
    assert!(on_field(&d, b));
    go(&mut d, P0, "Test More", &[]);
    assert!(!on_field(&d, b), "two -1/-1 counters");
    assert_eq!(counters(&d, w, "charge"), 2, "not chosen");
    assert!(object(&d, r).counters.is_empty());
    for p in 1..3 {
        assert_eq!((player_counters(&d, p, "poison"), player_counters(&d, p, "energy")), (2, 4));
    }
    assert_eq!(player_counters(&d, 0, "poison") + player_counters(&d, 0, "energy"), 0);
}

/// Each kind is its own event for a replacement: +1/+1 gets two with "that many plus one", charge
/// one.
/// CR: 701.34a, 614.1a
#[test]
fn add_counter_of_each_kind_replaced_per_kind() {
    let src = format!(
        r#"{SCALES}
(card "Test Setup" (cost {{0}}) (types sorcery)
  (spell (put-counters (permanents (subtype bear)) charge 2) (put-counters (permanents (subtype bear)) +1/+1 1)))
(card "Test More" (cost {{0}}) (types sorcery) (spell (add-counter-of-each-kind (permanents creature))))"#
    );
    let mut d = game(
        &src,
        vec![side(vec!["Test Bear", "Test Scales"], vec!["Test Setup", "Test More"]), side(vec!["Test Wall"], vec![])],
    );
    go(&mut d, P0, "Test Setup", &[]);
    let b = named(&d, "Test Bear");
    assert_eq!((counters(&d, b, "+1/+1"), counters(&d, b, "charge")), (2, 2));
    go(&mut d, P0, "Test More", &[]);
    assert_eq!((counters(&d, b, "+1/+1"), counters(&d, b, "charge")), (4, 3));
    assert!(object(&d, named(&d, "Test Wall")).counters.is_empty());
}

/// Moving a counter onto something that can't have it moves nothing: it isn't removed either.
/// CR: 122.5
#[test]
fn move_counters_to_what_cant_have_them() {
    let mut d = game(
        r#"(card "Test Pure" (cost {0}) (types creature) (subtypes elf) (pt 1 1)
  (static (affect this (cant-have-counters))))
(card "Test Setup" (cost {0}) (types sorcery) (spell (put-counters (permanents (subtype bear)) charge 2)))
(card "Test Move" (cost {0}) (types sorcery)
  (spell (target a (permanents creature)) (target b (permanents creature)) (move-counters a b)))"#,
        vec![side(vec!["Test Bear", "Test Pure"], vec!["Test Setup", "Test Move"]), Spec::default()],
    );
    go(&mut d, P0, "Test Setup", &[]);
    let (b, p) = (named(&d, "Test Bear"), named(&d, "Test Pure"));
    go(&mut d, P0, "Test Move", &[b, p]);
    assert_eq!(counters(&d, p, "charge"), 0);
    assert_eq!(counters(&d, b, "charge"), 2, "not removed");
}

/// Moving more counters than there are: as many as there are; nothing to a permanent that is gone
/// or itself, nothing of a kind that isn't there; replacements of putting apply to each.
/// CR: 122.5, 614.1a
#[test]
fn move_counters_options() {
    let src = format!(
        r#"{SCALES}
(card "Test Setup" (cost {{0}}) (types sorcery)
  (spell (put-counters (permanents (subtype bear)) +1/+1 2) (put-counters (permanents (subtype bear)) charge 1)))
(card "Test Move" (cost {{0}}) (types sorcery)
  (spell (target a (permanents creature)) (target b (permanents creature)) (move-counters a b 9 :kind charge)))
(card "Test Self" (cost {{0}}) (types sorcery)
  (spell (target a (permanents creature)) (move-counters a a)))
(card "Test Gone" (cost {{0}}) (types sorcery)
  (spell (target a (permanents creature)) (target b (permanents creature)) (destroy b) (move-counters a b)))
(card "Test All" (cost {{0}}) (types sorcery)
  (spell (target a (permanents creature)) (target b (permanents creature)) (move-counters a b)))"#
    );
    let spells = vec!["Test Setup", "Test Move", "Test Move", "Test Self", "Test Gone", "Test All"];
    let mut d =
        game(&src, vec![side(vec!["Test Bear", "Test Wall"], spells), side(vec!["Test Wall", "Test Scales"], vec![])]);
    go(&mut d, P0, "Test Setup", &[]);
    let b = named(&d, "Test Bear");
    assert_eq!(counters(&d, b, "+1/+1"), 3);
    let walls = all_named(&d, "Test Wall");
    go(&mut d, P0, "Test Move", &[b, walls[0]]);
    assert_eq!((counters(&d, b, "charge"), counters(&d, walls[0], "charge")), (0, 1));
    go(&mut d, P0, "Test Move", &[b, walls[0]]);
    assert_eq!(counters(&d, walls[0], "charge"), 1);
    go(&mut d, P0, "Test Self", &[b]);
    assert_eq!(counters(&d, b, "+1/+1"), 3);
    go(&mut d, P0, "Test Gone", &[b, walls[1]]);
    assert_eq!(counters(&d, b, "+1/+1"), 3, "the second object is gone");
    go(&mut d, P0, "Test All", &[b, walls[0]]);
    assert_eq!((counters(&d, b, "+1/+1"), counters(&d, walls[0], "+1/+1")), (0, 4), "3 moved, that many plus one put");
}

/// Counters on each of several players and permanents; none for a negative number; doubling
/// several, those with none staying without.
/// CR: 122.1, 107.1b, 701.10e
#[test]
fn put_and_double_counters() {
    let mut d = game(
        r#"(card "Test Put" (cost {0}) (types sorcery)
  (spell (put-counters (opponents) poison 3) (put-counters (permanents (subtype bear)) charge 3)
    (put-counters (permanents creature) charge (- 0 2)) (put-counters (players) poison (- 1 2))
    (double-counters (permanents creature) charge)))"#,
        vec![side(vec!["Test Bear", "Test Wall"], vec!["Test Put"]), side(vec!["Test Bear"], vec![]), Spec::default()],
    );
    go(&mut d, P0, "Test Put", &[]);
    for b in all_named(&d, "Test Bear") {
        assert_eq!(counters(&d, b, "charge"), 6);
    }
    assert!(object(&d, named(&d, "Test Wall")).counters.is_empty());
    assert_eq!((0..3).map(|p| player_counters(&d, p, "poison")).collect::<Vec<_>>(), vec![0, 3, 3]);
}

/// Removing more counters than there are removes those; the trigger sees that many.
/// CR: 122.1
#[test]
fn remove_more_counters_than_there_are() {
    let mut d = game(
        r#"(card "Test Rem" (cost {0}) (types sorcery)
  (spell (put-counters (permanents (subtype bear)) charge 2) (remove-counters (permanents creature) charge 5)))
(card "Test Watch" (cost {0}) (types enchantment)
  (triggered (counters-removed _ any :kind charge :amount n) (gain-life you n)))"#,
        vec![side(vec!["Test Bear", "Test Wall", "Test Watch"], vec!["Test Rem"]), Spec::default()],
    );
    go(&mut d, P0, "Test Rem", &[]);
    assert_eq!(counters(&d, named(&d, "Test Bear"), "charge"), 0);
    assert_eq!(d.game.life(P0), 22, "two removed, from one creature");
}

// ---------------------------------------------------------------------------------------------
// attach

const SWORDS: &str = r#"
(card "Test Small" (cost {0}) (types artifact) (subtypes equipment)
  (static (affect (enchanted) (set-base-pt 1 1)))
  (activated (cost) (target t (permanents creature)) (attach this t)))
(card "Test Large" (cost {0}) (types artifact) (subtypes equipment)
  (static (affect (enchanted) (set-base-pt 5 5)))
  (activated (cost) (target t (permanents creature)) (attach this t)))
(card "Test Watch" (cost {0}) (types enchantment) (triggered (unattached _ any) (gain-life you 1)))"#;

/// Attaching an Equipment gives it a new timestamp: of two that set the creature's power and
/// toughness, the one attached last wins.
/// CR: 701.3c, 613.7e
#[test]
fn attach_gives_a_new_timestamp() {
    let field = vec!["Test Small", "Test Large", "Test Bear", "Test Wall"];
    let mut d = game(SWORDS, vec![side(field, vec![]), Spec::default()]);
    let (s, l) = (named(&d, "Test Small"), named(&d, "Test Large"));
    let (b, w) = (named(&d, "Test Bear"), named(&d, "Test Wall"));
    activate_at(&mut d, s, w);
    activate_at(&mut d, l, b);
    assert_eq!(pt(&d, b), (Some(5), Some(5)));
    activate_at(&mut d, s, b);
    assert_eq!(pt(&d, b), (Some(1), Some(1)), "attached last");
    activate_at(&mut d, l, w);
    activate_at(&mut d, l, b);
    assert_eq!(pt(&d, b), (Some(5), Some(5)), "attached last");
}

/// Attaching to the creature it's already attached to does nothing: it doesn't become unattached.
/// CR: 701.3b
#[test]
fn attach_to_the_same_creature() {
    let field = vec!["Test Small", "Test Watch", "Test Bear", "Test Wall"];
    let mut d = game(SWORDS, vec![side(field, vec![]), Spec::default()]);
    let (s, b, w) = (named(&d, "Test Small"), named(&d, "Test Bear"), named(&d, "Test Wall"));
    activate_at(&mut d, s, b);
    activate_at(&mut d, s, b);
    assert_eq!(d.game.life(P0), 20, "it didn't become unattached");
    activate_at(&mut d, s, w);
    assert_eq!(d.game.life(P0), 21, "now it did");
}

/// Attaching something that isn't an Aura, Equipment or Fortification does nothing.
/// CR: 701.3b
#[test]
fn attach_a_plain_artifact() {
    let mut d = game(
        r#"(card "Test Glue" (cost {0}) (types sorcery)
  (spell (target a (permanents)) (target b (permanents)) (attach a b)))"#,
        vec![side(vec!["Test Bear", "Test Relic"], vec!["Test Glue"]), Spec::default()],
    );
    let (b, r) = (named(&d, "Test Bear"), named(&d, "Test Relic"));
    go(&mut d, P0, "Test Glue", &[r, b]);
    assert_eq!(object(&d, r).attached, None);
}

/// Attaching an Equipment to something it can't be attached to does nothing; unattaching leaves an Equipment on the battlefield and an Aura goes
/// to the graveyard.
/// CR: 701.3b, 701.3d, 704.5m
#[test]
fn attach_and_unattach_edge_cases() {
    let src = format!(
        r#"{SWORDS}
(card "Test Aura" (cost {{0}}) (types enchantment) (subtypes aura) (enchant creature))
(card "Test Glue" (cost {{0}}) (types sorcery)
  (spell (target a (permanents)) (target b (permanents)) (attach a b)))
(card "Test Loose" (cost {{0}}) (types sorcery) (spell (unattach (permanents))))"#
    );
    let field = vec!["Test Small", "Test Bear", "Test Wall", "Test Relic"];
    let mut d = game(&src, vec![side(field, vec!["Test Glue", "Test Aura", "Test Loose"]), Spec::default()]);
    let (s, b) = (named(&d, "Test Small"), named(&d, "Test Bear"));
    let (w, r) = (named(&d, "Test Wall"), named(&d, "Test Relic"));
    activate_at(&mut d, s, b);
    go(&mut d, P0, "Test Glue", &[s, r]);
    assert_eq!(object(&d, s).attached, Some(b), "not to a noncreature: it doesn't move");
    go(&mut d, P0, "Test Aura", &[w]);
    assert_eq!(object(&d, named(&d, "Test Aura")).attached, Some(w));
    go(&mut d, P0, "Test Loose", &[]);
    assert_eq!(object(&d, s).attached, None);
    assert!(all_named(&d, "Test Aura").is_empty() && graveyard(&d, 0).contains(&"Test Aura".to_string()));
}

// ---------------------------------------------------------------------------------------------
// damage, fights, life

/// Damage isn't dealt to a permanent that isn't a creature, planeswalker or battle.
/// CR: 120.1
#[test]
fn damage_to_a_noncreature() {
    let mut d = game(
        r#"(card "Test Zap" (cost {0}) (types sorcery)
  (spell (target t (permanents)) (as n (damage this 2 t)) (gain-life you n)))
(card "Test Watch" (cost {0}) (types enchantment)
  (triggered (dealt-damage :to-object (_ artifact) :amount n) (gain-life you (* 10 n))))"#,
        vec![side(vec!["Test Relic", "Test Watch"], vec!["Test Zap"]), Spec::default()],
    );
    let r = named(&d, "Test Relic");
    go(&mut d, P0, "Test Zap", &[r]);
    assert_eq!((d.game.life(P0), object(&d, r).damage), (20, 0));
}

/// `as` binds the damage dealt after replacement and prevention: doubled, lessened to nothing.
/// CR: 120.1, 614.1a
#[test]
fn damage_amount_bound() {
    for (amount, gained) in [("(* 2 n)", 6), ("(- n 1)", 2), ("(- n 5)", 0)] {
        let src = format!(
            r#"(card "Test Law" (cost {{0}}) (types enchantment)
  (static (replace (dealt-damage :amount n) (modify (amount {amount})))))
(card "Test Zap" (cost {{0}}) (types sorcery)
  (spell (target t (permanents creature)) (as n (damage this 3 t)) (gain-life you n)))"#
        );
        let mut d = game(&src, vec![side(vec!["Test Law"], vec!["Test Zap"]), side(vec!["Test Wall"], vec![])]);
        let w = named(&d, "Test Wall");
        go(&mut d, P0, "Test Zap", &[w]);
        assert_eq!(d.game.life(P0), 20 + gained, "{amount}");
    }
}

/// Damage dealt by a creature that has left: lifelink and deathtouch as it last existed; its last
/// controller gains the life.
/// CR: 608.2h, 702.15c, 702.2c
#[test]
fn damage_from_a_source_that_left() {
    let mut d = game(
        r#"(card "Test Viper" (cost {0}) (types creature) (pt 3 3) (keyword lifelink) (keyword deathtouch))
(card "Test Spite" (cost {0}) (types sorcery)
  (spell (target a (permanents (has lifelink))) (target b (permanents (subtype wall)))
    (let n (power a)) (destroy a) (damage a n b)))"#,
        vec![side(vec![], vec!["Test Steal", "Test Spite"]), side(vec!["Test Viper", "Test Wall"], vec![])],
    );
    let (v, w) = (named(&d, "Test Viper"), named(&d, "Test Wall"));
    go(&mut d, P0, "Test Steal", &[v]);
    go(&mut d, P0, "Test Spite", &[v, w]);
    assert!(!on_field(&d, w), "deathtouch");
    assert_eq!((d.game.life(P0), d.game.life(P1)), (23, 20), "its last controller");
}

/// A creature fighting itself deals itself twice its power; one fighting a creature that has left
/// deals and is dealt no damage; a negative power deals none.
/// CR: 701.14a, 701.14b, 701.14c, 107.1b
#[test]
fn fight_edge_cases() {
    let mut d = game(
        r#"(card "Test Ogre" (cost {0}) (types creature) (pt 3 7))
(card "Test Self" (cost {0}) (types sorcery) (spell (target a (permanents creature)) (fight a a)))
(card "Test Weak" (cost {0}) (types sorcery)
  (spell (target a (permanents creature)) (target b (permanents creature))
    (effect :end-of-turn (affect a (modify-pt -5 0))) (fight a b)))
(card "Test Late" (cost {0}) (types sorcery)
  (spell (target a (permanents creature)) (target b (permanents creature)) (move b :to hand) (fight a b)))"#,
        vec![
            side(vec!["Test Ogre"], vec!["Test Self", "Test Weak", "Test Late"]),
            side(vec!["Test Bear", "Test Wall"], vec![]),
        ],
    );
    let (o, b, w) = (named(&d, "Test Ogre"), named(&d, "Test Bear"), named(&d, "Test Wall"));
    go(&mut d, P0, "Test Late", &[o, b]);
    assert_eq!(object(&d, o).damage, 0, "the other left");
    go(&mut d, P0, "Test Self", &[o]);
    assert_eq!(object(&d, o).damage, 6);
    go(&mut d, P0, "Test Weak", &[o, w]);
    assert_eq!((object(&d, o).damage, object(&d, w).damage), (6, 0));
}

/// Removing marked damage makes room for more; it also forgets that some was from a deathtouch
/// source, as here before state-based actions are checked.
/// CR: 701.19a, 704.5g, 704.5h
#[test]
fn remove_damage() {
    let mut d = game(
        r#"(card "Test Zap" (cost {0}) (types sorcery) (spell (target t (permanents creature)) (damage this 5 t)))
(card "Test Heal" (cost {0}) (types sorcery) (spell (remove-damage (permanents creature))))
(card "Test Snake" (cost {0}) (types creature) (pt 1 1) (keyword deathtouch)
  (activated (cost) (target t (permanents (subtype wall))) (damage this 1 t) (remove-damage t)))"#,
        vec![side(vec!["Test Snake"], vec!["Test Zap", "Test Heal", "Test Zap"]), side(vec!["Test Wall"], vec![])],
    );
    let (w, s) = (named(&d, "Test Wall"), named(&d, "Test Snake"));
    go(&mut d, P0, "Test Zap", &[w]);
    go(&mut d, P0, "Test Heal", &[]);
    assert_eq!(object(&d, w).damage, 0);
    go(&mut d, P0, "Test Zap", &[w]);
    assert!(on_field(&d, w), "5 + 5 damage, the first 5 removed");
    activate_at(&mut d, s, w);
    assert!(on_field(&d, w), "the deathtouch damage was removed before state-based actions");
}

/// Life: gaining or losing 0 or less is no event; set to a number it can't change to, it stays.
/// CR: 119.3, 119.5, 119.7, 119.8, 107.1b
#[test]
fn life_edge_cases() {
    let mut d = game(
        r#"(card "Test Zero" (cost {0}) (types sorcery)
  (spell (gain-life you 0) (lose-life you (- 2 5)) (gain-life you (- 1 2))))
(card "Test Set" (cost {0}) (types sorcery) (spell (for-each p (players) (set-life p 10))))
(card "Test Watch" (cost {0}) (types enchantment)
  (triggered (gains-life you) (draw you 1)) (triggered (loses-life you) (draw you 1)))
(card "Test Fixed" (cost {0}) (types enchantment) (static (affect you (life-cant-change))))"#,
        vec![
            side(vec!["Test Watch"], vec!["Test Zero", "Test Set"]),
            side(vec!["Test Fixed"], vec![]),
            Spec::default(),
        ],
    );
    let before = hand(&d, 0);
    go(&mut d, P0, "Test Zero", &[]);
    assert_eq!((hand(&d, 0), d.game.life(P0)), (before - 1, 20));
    go(&mut d, P0, "Test Set", &[]);
    assert_eq!([P0, P1, P2].map(|p| d.game.life(p)), [10, 20, 10]);
}

// ---------------------------------------------------------------------------------------------
// combat

const PEACE: &str = r#"
(card "Test Peace" (cost {0}) (types instant) (spell (target t (permanents creature)) (remove-from-combat t)))"#;

/// Removed from combat: an attacker deals no combat damage and stays tapped; removing a creature
/// that isn't in combat does nothing.
/// CR: 506.4
#[test]
fn remove_an_attacker_from_combat() {
    let field = vec!["Test Bear", "Test Wall"];
    let mut d = game(PEACE, vec![side(field, vec!["Test Peace", "Test Peace"]), Spec::default()]);
    let (b, w) = (named(&d, "Test Bear"), named(&d, "Test Wall"));
    attack(&mut d, Response::Attack { attacker: b, defender: P1 });
    go(&mut d, P0, "Test Peace", &[w]);
    assert!(object(&d, b).attacking);
    go(&mut d, P0, "Test Peace", &[b]);
    assert!(!object(&d, b).attacking && object(&d, b).tapped);
    d.pass_until(|g| g.step() == Some(Step::EndOfCombat));
    assert_eq!(d.game.life(P1), 20);
}

/// A blocker removed from combat: the attacker stays blocked; neither deals damage to anything.
/// CR: 506.4, 509.1h, 510.1c
#[test]
fn remove_a_blocker_from_combat() {
    let mut d = game(PEACE, vec![side(vec!["Test Bear"], vec!["Test Peace"]), side(vec!["Test Wall"], vec![])]);
    let (b, w) = (named(&d, "Test Bear"), named(&d, "Test Wall"));
    attack(&mut d, Response::Attack { attacker: b, defender: P1 });
    d.pass_until(|g| matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Declare(DeclareKind::Blockers))));
    d.answer(Response::Block { blocker: w, attacker: b });
    if legal(&d).contains(&Response::Done) {
        d.answer(Response::Done);
    }
    play(&mut d, |_| None, settled);
    go(&mut d, P0, "Test Peace", &[w]);
    d.pass_until(|g| g.step() == Some(Step::EndOfCombat));
    assert_eq!((d.game.life(P1), object(&d, w).damage, object(&d, b).damage), (20, 0, 0));
}

// ---------------------------------------------------------------------------------------------
// spells

/// `(counter S :to hand)`: a spell cast with flashback is exiled all the same; `as` binds nothing
/// for a spell that can't be countered.
/// CR: 701.6a, 702.34a, 101.2
#[test]
fn counter_to_hand() {
    let mut d = game(
        r#"(card "Test Remand" (cost {0}) (types instant)
  (spell (target s (spells)) (as c (counter s :to hand)) (gain-life you (count c))))
(card "Test Sure" (cost {0}) (types instant)
  (static :zone stack (affect this (cant-be-countered))) (spell (lose-life you 5)))
(card "Test Back" (cost {3}) (types sorcery) (flashback (cost {0})) (spell (draw you 1)))"#,
        vec![
            Spec {
                hand: vec!["Test Sure", "Test Remand", "Test Remand"],
                graveyard: vec!["Test Back"],
                ..Spec::default()
            },
            Spec::default(),
        ],
    );
    d.cast(P0, "Test Sure", &[], vec![]);
    let s = d.game.stack_top().unwrap();
    go(&mut d, P0, "Test Remand", &[s]);
    assert_eq!(d.game.life(P0), 15, "not countered, nothing bound");
    let back = in_graveyard(&d, "Test Back");
    let cast = legal(&d)
        .into_iter()
        .find(|r| matches!(r, Response::Cast(o) if *o == back) || format!("{r:?}").contains("Flashback"))
        .unwrap_or_else(|| panic!("flashback: {:?}", legal(&d)));
    d.answer(cast);
    d.pay(vec![]);
    let s = d.game.stack_top().unwrap();
    go(&mut d, P0, "Test Remand", &[s]);
    assert_eq!(exiled(&d), vec!["Test Back"]);
    assert_eq!(hand(&d, 0), 0);
}

/// Countering an ability removes it from the stack (whatever `:to` says); a spell already countered
/// is an illegal target.
/// CR: 701.6a, 608.2b
#[test]
fn counter_an_ability_to_exile() {
    let mut d = game(
        r#"(card "Test Font" (cost {0}) (types artifact) (activated (cost (tap)) (gain-life you 3)))
(card "Test No" (cost {0}) (types instant)
  (spell (target s (union (spells) (abilities))) (as c (counter s :to exile)) (gain-life you (* 10 (count c)))))"#,
        vec![side(vec!["Test Font"], vec!["Test No", "Test No"]), Spec::default()],
    );
    let f = named(&d, "Test Font");
    d.activate(f);
    play(&mut d, |_| None, stacked(1));
    let a = d.game.stack_top().unwrap();
    d.cast(P0, "Test No", &[TargetChoice::Object(a)], vec![]);
    go(&mut d, P0, "Test No", &[a]);
    assert_eq!(d.game.life(P0), 20);
    assert!(exiled(&d).is_empty());
}

/// Copying an activated ability under another player's control: that player is "you"; the copy
/// isn't activated. A copy can be copied.
/// CR: 707.10, 109.5
#[test]
fn copy_an_ability_for_each_player() {
    let mut d = game(
        r#"(card "Test Font" (cost {0}) (types artifact) (activated (cost (tap)) (gain-life you 3)))
(card "Test Share" (cost {0}) (types instant)
  (spell (target s (abilities)) (for-each p (opponents) (as c (copy-spell s :by p)) (copy-spell c :by p))))"#,
        vec![side(vec!["Test Font"], vec!["Test Share"]), Spec::default(), Spec::default()],
    );
    let f = named(&d, "Test Font");
    d.activate(f);
    play(&mut d, |_| None, stacked(1));
    let a = d.game.stack_top().unwrap();
    go(&mut d, P0, "Test Share", &[a]);
    assert_eq!([P0, P1, P2].map(|p| d.game.life(p)), [23, 26, 26]);
}

/// A copied spell keeps X and its target; `as` binds the copy, whose target may be changed.
/// CR: 707.10, 707.10c
#[test]
fn copy_spell_keeps_x() {
    let mut d = game(
        r#"(card "Test Blaze" (cost {X}) (types sorcery) (spell (target p (players)) (damage this x p)))
(card "Test Fork" (cost {0}) (types instant)
  (spell (target s (spells sorcery)) (as c (copy-spell s)) (choose-new-targets c)))"#,
        vec![
            side(vec!["Mountain", "Mountain", "Mountain"], vec!["Test Blaze", "Test Fork"]),
            Spec::default(),
            Spec::default(),
        ],
    );
    let b = d.find(P0, "Test Blaze", false);
    d.answer(Response::Cast(b));
    play(
        &mut d,
        |d| match d.pending() {
            DecisionKind::ChooseNumber { reason: Reason::ChooseX, .. } => Some(Response::Number(3)),
            DecisionKind::ChooseTarget { .. } => Some(Response::Target(TargetChoice::Player(P1))),
            DecisionKind::ManaAbilities => {
                legal(d).into_iter().find(|r| matches!(r, Response::ActivateMana { .. })).or(Some(Response::Done))
            }
            _ => None,
        },
        stacked(1),
    );
    let s = d.game.stack_top().unwrap();
    d.cast(P0, "Test Fork", &[TargetChoice::Object(s)], vec![]);
    play(&mut d, |d| legal(d).into_iter().find(|r| *r == Response::Target(TargetChoice::Player(P2))), settled);
    assert_eq!([P1, P2].map(|p| d.game.life(p)), [17, 17]);
}

/// "Change a target" changes one target only: a spell with two targets keeps the other (Spellskite).
/// CR: 115.7b
#[test]
fn retarget_changes_one_target() {
    let mut d = game(
        r#"(card "Test Twofer" (cost {0}) (types instant)
  (spell (target a (permanents artifact)) (target b (permanents creature))
    (put-counters a charge 1) (put-counters b +1/+1 1)))"#,
        vec![side(vec!["Test Relic", "Test Bear"], vec!["Test Twofer"]), side(vec!["Spellskite", "Island"], vec![])],
    );
    let (r, b, k) = (named(&d, "Test Relic"), named(&d, "Test Bear"), named(&d, "Spellskite"));
    d.cast(P0, "Test Twofer", &[TargetChoice::Object(r), TargetChoice::Object(b)], vec![]);
    let s = d.game.stack_top().unwrap();
    d.answer(Response::Pass);
    activate_at(&mut d, k, s);
    let moved = counters(&d, k, "charge") + counters(&d, k, "+1/+1");
    let kept = counters(&d, r, "charge") + counters(&d, b, "+1/+1");
    assert_eq!((moved, kept), (1, 1), "one of the two targets changed");
}

/// The player changing a target chooses which one.
/// CR: 115.7b
#[test]
fn retarget_chooses_which_target() {
    let mut d = game(
        r#"(card "Test Twofer" (cost {0}) (types instant)
  (spell (target a (permanents artifact)) (target b (permanents creature))
    (put-counters a charge 1) (put-counters b +1/+1 1)))"#,
        vec![side(vec!["Test Relic", "Test Bear"], vec!["Test Twofer"]), side(vec!["Spellskite", "Island"], vec![])],
    );
    let (r, b, k) = (named(&d, "Test Relic"), named(&d, "Test Bear"), named(&d, "Spellskite"));
    d.cast(P0, "Test Twofer", &[TargetChoice::Object(r), TargetChoice::Object(b)], vec![]);
    let s = d.game.stack_top().unwrap();
    d.answer(Response::Pass);
    d.activate(k);
    let t = Response::Target(TargetChoice::Object(s));
    play(
        &mut d,
        |d| match d.pending() {
            DecisionKind::ChooseNumber { reason: Reason::ChangeTarget { targets }, .. } => {
                assert_eq!(d.decider(), P1);
                let i = targets.iter().position(|t| *t == TargetChoice::Object(b)).unwrap();
                Some(Response::Number(i as u32))
            }
            _ => legal(d).contains(&t).then(|| t.clone()),
        },
        settled,
    );
    assert_eq!((counters(&d, r, "charge"), counters(&d, k, "+1/+1"), counters(&d, b, "+1/+1")), (1, 1, 0));
}

const OFFER: &str = r#"
(card "Test Costly" (cost {9}) (types sorcery) (spell (additional-cost (cost (pay-life 2))) (gain-life you 10)))
(card "Test Dear" (cost {9}) (types sorcery) (spell (gain-life you 10)))
(card "Test Tax" (cost {0}) (types enchantment) (static (cost-increase (mana-value = 9) 1)))
(card "Test Offer" (cost {0}) (types sorcery)
  (spell (target c (cards-in you graveyard)) (as s (cast-paying c (cost (pay-life 3)))) (gain-life you (* 50 (count s)))))
(card "Test Sell" (cost {0}) (types sorcery)
  (spell (target c (cards-in you graveyard)) (as s (cast-paying c (cost {1}))) (gain-life you (* 50 (count s)))))"#;

/// Cast now for another cost: an additional cost is still paid, `as` binds the spell; a land isn't
/// cast.
/// CR: 608.2g, 118.9, 118.9d
#[test]
fn cast_paying() {
    let mut d = game(
        OFFER,
        vec![
            Spec {
                hand: vec!["Test Offer", "Test Offer"],
                graveyard: vec!["Test Costly", "Plains"],
                ..Spec::default()
            },
            Spec::default(),
        ],
    );
    let land = in_graveyard(&d, "Plains");
    go(&mut d, P0, "Test Offer", &[land]);
    assert_eq!(d.game.life(P0), 20, "a land isn't cast");
    assert!(graveyard(&d, 0).contains(&"Plains".to_string()));
    let c = in_graveyard(&d, "Test Costly");
    go(&mut d, P0, "Test Offer", &[c]);
    assert_eq!(d.game.life(P0), 20 - 3 - 2 + 50 + 10, "both costs paid, cast, bound");
}

/// Cast now for a mana cost: a tax is added to it; unpayable, the card stays where it is and `as`
/// binds nothing.
/// CR: 608.2g, 601.2f, 601.2h
#[test]
fn cast_paying_taxed() {
    for (taxed, lands) in [(false, 0), (false, 1), (true, 1), (true, 2)] {
        let mut field = vec!["Plains"; lands];
        if taxed {
            field.push("Test Tax");
        }
        let mut d = game(
            OFFER,
            vec![
                Spec { battlefield: field, hand: vec!["Test Sell"], graveyard: vec!["Test Dear"], ..Spec::default() },
                Spec::default(),
            ],
        );
        let c = in_graveyard(&d, "Test Dear");
        d.cast(P0, "Test Sell", &[TargetChoice::Object(c)], vec![]);
        play(
            &mut d,
            |d| match d.pending() {
                DecisionKind::ManaAbilities => {
                    legal(d).into_iter().find(|r| matches!(r, Response::ActivateMana { .. })).or(Some(Response::Done))
                }
                _ => None,
            },
            settled,
        );
        let can = lands > usize::from(taxed);
        assert_eq!(d.game.life(P0), if can { 80 } else { 20 }, "taxed: {taxed}, {lands} lands");
        assert!(graveyard(&d, 0).contains(&"Test Dear".to_string()), "resolved or never moved");
    }
}

/// A player wins by an effect although an opponent can't lose the game.
/// CR: 104.2b, 104.1
#[test]
fn win_although_an_opponent_cant_lose() {
    let mut d = game(
        r#"(card "Test Undead" (cost {0}) (types enchantment) (static (forbid (loses-game you))))
(card "Test Win" (cost {0}) (types sorcery) (spell (win-game you)))"#,
        vec![side(vec![], vec!["Test Win"]), side(vec!["Test Undead"], vec![]), Spec::default()],
    );
    d.cast(P0, "Test Win", &[], vec![]);
    play(&mut d, |_| None, |g| g.outcome().is_some() || settled(g));
    assert_eq!(format!("{:?}", d.game.outcome()), format!("{:?}", Some(Outcome::Win(P0))));
}

/// A player loses the game by an effect and leaves it, and the game goes on without them; several
/// losing at once lose together (a draw when no one is left); a player who can't lose doesn't.
/// CR: 104.3e, 104.4a, 101.2, 800.4a
#[test]
fn players_lose_the_game_by_an_effect() {
    const LOSE: &str = r#"(card "Test Undead" (cost {0}) (types enchantment) (static (forbid (loses-game you))))
(card "Test Doom" (cost {0}) (types sorcery) (spell (target t (opponents)) (lose-game t)))
(card "Test Purge" (cost {0}) (types sorcery) (spell (together (for-each p (opponents) (lose-game p)))))
(card "Test End" (cost {0}) (types sorcery) (spell (together (for-each p (players) (lose-game p)))))
(card "Test Rock" (cost {0}) (types artifact))"#;
    let three = |hand: &'static str, undead: bool| {
        game(
            LOSE,
            vec![
                side(vec![], vec![hand]),
                side(vec!["Test Rock"], vec![]),
                side(if undead { vec!["Test Undead"] } else { vec![] }, vec![]),
            ],
        )
    };
    // One target: that opponent loses and leaves (what they own goes with them); two remain.
    let mut d = three("Test Doom", false);
    d.cast(P0, "Test Doom", &[TargetChoice::Player(P1)], vec![]);
    play(&mut d, |_| None, |g| g.outcome().is_some() || settled(g));
    assert_eq!(d.game.outcome(), None, "two players remain");
    let v = d.game.view(Audience::Omniscient);
    assert!(v.players[1].lost && !v.players[2].lost);
    assert!(v.battlefield.is_empty(), "800.4a: the Rock, the only permanent, left with its owner");
    // Each opponent: both lose at once, and the caster wins (104.2a).
    let mut d = three("Test Purge", false);
    d.cast(P0, "Test Purge", &[], vec![]);
    play(&mut d, |_| None, |g| g.outcome().is_some() || settled(g));
    assert_eq!(format!("{:?}", d.game.outcome()), format!("{:?}", Some(Outcome::Win(P0))));
    // 101.2: a player who can't lose stays; the other opponent loses.
    let mut d = three("Test Purge", true);
    d.cast(P0, "Test Purge", &[], vec![]);
    play(&mut d, |_| None, |g| g.outcome().is_some() || settled(g));
    assert_eq!(d.game.outcome(), None);
    let v = d.game.view(Audience::Omniscient);
    assert!(v.players[1].lost && !v.players[2].lost);
    // Every player at once: no one is left, a draw (104.4a).
    let mut d = three("Test End", false);
    d.cast(P0, "Test End", &[], vec![]);
    play(&mut d, |_| None, |g| g.outcome().is_some() || settled(g));
    assert_eq!(format!("{:?}", d.game.outcome()), format!("{:?}", Some(Outcome::Draw)));
}

// ---------------------------------------------------------------------------------------------
// face down

const HIDE: &str = r#"
(card "Test Hide" (cost {0}) (types sorcery) (spell (target t (permanents)) (turn-face-down t)))
(card "Test Show" (cost {0}) (types sorcery) (spell (turn-face-up (permanents creature))))
(card "Test Manifest" (cost {0}) (types sorcery)
  (spell (as m (manifest (top-of-library you 1))) (gain-life you (count m))))
(card "Test Cloak" (cost {0}) (types sorcery) (spell (cloak (top-of-library you 1))))
(card "Test Spell" (cost {0}) (types instant) (spell (gain-life you 1)))
(card "Test Peek" (cost {0}) (types enchantment) (triggered (turned-face-up _ any) (gain-life you 100)))"#;

/// Turned face down: a 2/2 creature with no name, color, subtypes or abilities; counters, damage
/// and its controller stay; turned face up it is itself again.
/// CR: 708.2a, 708.8
#[test]
fn turn_face_down_and_up() {
    let src = format!(
        r#"{HIDE}
(card "Test Flyer" (cost {{U}}) (types creature) (subtypes bird) (pt 3 5) (keyword flying))
(card "Test Plus" (cost {{0}}) (types sorcery)
  (spell (target c (permanents creature)) (put-counters c +1/+1 1) (damage this 1 c)))"#
    );
    let mut d = game(
        &src,
        vec![side(vec!["Test Peek"], vec!["Test Plus", "Test Hide", "Test Show"]), side(vec!["Test Flyer"], vec![])],
    );
    let f = named(&d, "Test Flyer");
    go(&mut d, P0, "Test Plus", &[f]);
    go(&mut d, P0, "Test Hide", &[f]);
    let c = d.game.chars(f).unwrap();
    assert_eq!((c.name.as_str(), c.colors, c.subtypes.len(), c.mana_cost.is_none()), ("", 0, 0, true));
    assert!(!c.has("flying"));
    assert_eq!(c.controller, P1);
    assert_eq!(pt(&d, f), (Some(3), Some(3)), "2/2 and its counter");
    assert_eq!(object(&d, f).damage, 1);
    go(&mut d, P0, "Test Show", &[]);
    assert_eq!(pt(&d, f), (Some(4), Some(6)));
    assert_eq!(d.game.life(P0), 120, "turned face up once, and nothing else was");
}

/// `face-down`: what a static ability affects and a target may be; and a face-down creature that
/// died is read as it last existed (face down), though its card is face up in the graveyard.
/// CR: 708.2, 608.2h
#[test]
fn face_down_predicate() {
    let src = format!(
        r#"{HIDE}
(card "Test Bear" (cost {{0}}) (types creature) (pt 2 2))
(card "Test Veil" (cost {{0}}) (types enchantment)
  (static (affect (permanents (and creature face-down (controlled-by you))) (modify-pt 0 1)))
  (triggered (dies _ (and creature face-down (controlled-by you))) (gain-life you 5)))
(card "Test Unmask" (cost {{0}}) (types sorcery)
  (spell (target t (permanents (and creature face-down))) (destroy t)))"#
    );
    let mut d = game(
        &src,
        vec![side(vec!["Test Veil", "Test Bear", "Test Bear"], vec!["Test Hide", "Test Unmask"]), side(vec![], vec![])],
    );
    let bears: Vec<ObjectId> =
        d.game.battlefield().iter().copied().filter(|&o| pt(&d, o) == (Some(2), Some(2))).collect();
    let (hidden, open) = (bears[0], bears[1]);
    go(&mut d, P0, "Test Hide", &[hidden]);
    assert_eq!(pt(&d, hidden), (Some(2), Some(3)), "a face-down 2/2, +0/+1");
    assert_eq!(pt(&d, open), (Some(2), Some(2)), "a face-up one isn't affected");
    let life = d.game.life(P0);
    go(&mut d, P0, "Test Unmask", &[hidden]);
    assert_eq!(d.game.life(P0), life + 5, "it died face down: the trigger read it as it last existed");
    assert!(d.game.battlefield().contains(&open), "the face-up Bear was never a legal target");
}

/// Whether a card can be cast face down is judged at the cost of the face-down spell it would be:
/// "face-down creature spells cost {1} less" makes {3} into {2}; "blue spells cost {1} less" doesn't
/// apply to it (a face-down spell has no color).
/// CR: 601.2f, 708.2a, 702.37c
#[test]
fn face_down_cast_is_judged_as_the_face_down_spell() {
    let src = r#"(card "Test Morpher" (cost {4}{U}{U}) (types creature) (pt 4 4) (keyword morph {2}{U}))
(card "Test Shroud" (cost {0}) (types enchantment)
  (static (cost-reduction (and creature face-down (controlled-by you)) 1)))
(card "Test Tide" (cost {0}) (types enchantment)
  (static (cost-reduction (and (color blue) (controlled-by you)) 1)))"#;
    for (helper, offered) in [("Test Shroud", true), ("Test Tide", false)] {
        let d = game(src, vec![side(vec![helper, "Island", "Island"], vec!["Test Morpher"]), side(vec![], vec![])]);
        let morpher = d.find(P0, "Test Morpher", false);
        let mut l = Vec::new();
        d.game.legal(&mut l);
        assert_eq!(l.contains(&Response::Cast(morpher)), offered, "{helper}: face down for {{2}} with two Islands");
    }
}

/// A double-faced permanent can't be turned face down.
/// CR: 712.13
#[test]
fn double_faced_isnt_turned_face_down() {
    let src = format!(
        r#"{HIDE}
(card "Test Day" (cost {{0}}) (types creature) (pt 1 1)
  (back-face "Test Night" (types creature) (colors green) (pt 4 4)))"#
    );
    let mut d = game(&src, vec![side(vec!["Test Day"], vec!["Test Hide"]), Spec::default()]);
    let o = named(&d, "Test Day");
    go(&mut d, P0, "Test Hide", &[o]);
    assert_eq!(d.game.chars(o).unwrap().name, "Test Day", "nothing happens");
}

/// A face-down permanent can't be turned face down: a cloaked one keeps ward, and who knows the
/// card doesn't change.
/// CR: 708.2b
#[test]
fn face_down_isnt_turned_face_down_again() {
    let mut d = game(
        HIDE,
        vec![
            Spec { hand: vec!["Test Cloak", "Test Hide"], library: Some(vec!["Test Wall"; 10]), ..Spec::default() },
            Spec::default(),
        ],
    );
    go(&mut d, P0, "Test Cloak", &[]);
    let o = d.game.battlefield()[0];
    assert!(d.game.chars(o).unwrap().has("ward"));
    go(&mut d, P0, "Test Hide", &[o]);
    assert!(d.game.chars(o).unwrap().has("ward"));
    let seen = |p| d.game.view(Audience::Player(p)).battlefield[0].card.is_some();
    assert_eq!((seen(P0), seen(P1)), (true, false));
}

/// A manifested instant told to turn face up stays face down; no "turned face up" trigger.
/// CR: 701.40g
#[test]
fn manifested_instant_stays_face_down() {
    let mut d = game(
        HIDE,
        vec![
            Spec {
                battlefield: vec!["Test Peek"],
                hand: vec!["Test Manifest", "Test Show"],
                library: Some(vec!["Test Spell"; 10]),
                ..Spec::default()
            },
            Spec::default(),
        ],
    );
    go(&mut d, P0, "Test Manifest", &[]);
    assert_eq!(d.game.life(P0), 21, "`as` binds the manifested permanent");
    let o = d.game.battlefield().iter().copied().find(|&o| pt(&d, o) == (Some(2), Some(2))).unwrap();
    go(&mut d, P0, "Test Show", &[]);
    assert_eq!(pt(&d, o), (Some(2), Some(2)), "still face down");
    assert_eq!(d.game.life(P0), 21);
}

/// A face-up permanent told to turn face up doesn't turn: no trigger.
/// CR: 708.8
#[test]
fn face_up_isnt_turned_face_up() {
    let mut d = game(HIDE, vec![side(vec!["Test Peek", "Test Bear"], vec!["Test Show"]), Spec::default()]);
    go(&mut d, P0, "Test Show", &[]);
    assert_eq!(d.game.life(P0), 20);
}

/// Manifesting the top card of each opponent's library: under your control, known to you only,
/// going to its owner's graveyard; from an empty library nothing.
/// CR: 701.40a, 708.5, 708.9
#[test]
fn manifest_an_opponents_card() {
    let mut d = game(
        r#"(card "Test Take" (cost {0}) (types sorcery)
  (spell (for-each p (opponents) (manifest (top-of-library p 1)))))"#,
        vec![
            side(vec![], vec!["Test Take", "Test Kill"]),
            Spec { library: Some(vec!["Test Wall"; 10]), ..Spec::default() },
            Spec { library: Some(vec![]), ..Spec::default() },
        ],
    );
    go(&mut d, P0, "Test Take", &[]);
    assert_eq!(d.game.battlefield().len(), 1);
    let o = d.game.battlefield()[0];
    assert_eq!(d.game.chars(o).unwrap().controller, P0);
    let seen = |p| d.game.view(Audience::Player(p)).battlefield[0].card.is_some();
    assert_eq!((seen(P0), seen(P1), seen(P2)), (true, false, false));
    go(&mut d, P0, "Test Kill", &[o]);
    assert_eq!(graveyard(&d, 1), vec!["Test Wall"]);
}

// ---------------------------------------------------------------------------------------------
// designations, saddle, keyword actions

/// A designation ends when the object leaves, isn't copied, can be given to several with a value,
/// given again (the new value), and taken away.
/// CR: 701.37b, 400.7
#[test]
fn designate_and_undesignate() {
    let src = format!(
        r#"{TWIN}{BLINK}
(card "Test Mark" (cost {{0}}) (types sorcery) (spell (designate (permanents creature) monstrous 3)))
(card "Test Remark" (cost {{0}}) (types sorcery) (spell (designate (permanents (subtype bear)) monstrous 5)))
(card "Test Unmark" (cost {{0}}) (types sorcery) (spell (undesignate (permanents (subtype wall)) monstrous)))
(card "Test Law" (cost {{0}}) (types enchantment)
  (static (affect (permanents creature) (modify-pt (designation-value it monstrous) 0)))
  (static (affect (permanents (designated monstrous)) (modify-pt 0 1))))"#
    );
    let spells = vec!["Test Mark", "Test Remark", "Test Unmark", "Test Twin", "Test Blink", "Test Unmark"];
    let mut d = game(&src, vec![side(vec!["Test Law", "Test Bear"], spells), side(vec!["Test Wall"], vec![])]);
    let (b, w) = (named(&d, "Test Bear"), named(&d, "Test Wall"));
    go(&mut d, P0, "Test Unmark", &[]);
    go(&mut d, P0, "Test Mark", &[]);
    assert_eq!((pt(&d, b), pt(&d, w)), ((Some(5), Some(3)), (Some(3), Some(8))));
    go(&mut d, P0, "Test Remark", &[]);
    assert_eq!(pt(&d, b), (Some(7), Some(3)), "replaced, not added");
    go(&mut d, P0, "Test Unmark", &[]);
    assert_eq!((pt(&d, b), pt(&d, w)), ((Some(7), Some(3)), (Some(0), Some(7))));
    go(&mut d, P0, "Test Twin", &[b]);
    let t = token(&d, &[]);
    assert_eq!(pt(&d, t), (Some(2), Some(2)), "not copied");
    go(&mut d, P0, "Test Blink", &[b]);
    let nb = all_named(&d, "Test Bear").into_iter().find(|&o| o != t).unwrap();
    assert_eq!(pt(&d, nb), (Some(2), Some(2)), "a new object");
}

/// Saddled by an effect: several at once, another player's too; it isn't copied, and one that left
/// and came back isn't saddled; over at the turn's end.
/// CR: 702.171a, 702.171b
#[test]
fn become_saddled() {
    let src = format!(
        r#"{TWIN}{BLINK}
(card "Test Saddle" (cost {{0}}) (types sorcery)
  (spell (become-saddled (permanents creature) :by (permanents (subtype wall)))))
(card "Test Law" (cost {{0}}) (types enchantment)
  (static (affect (permanents saddled) (modify-pt 10 0)))
  (static (affect (permanents creature) (modify-pt 0 (count (saddlers it))))))"#
    );
    let mut d = game(
        &src,
        vec![
            side(vec!["Test Law", "Test Wall"], vec!["Test Saddle", "Test Twin", "Test Blink"]),
            side(vec!["Test Bear"], vec![]),
        ],
    );
    let (b, w) = (named(&d, "Test Bear"), named(&d, "Test Wall"));
    go(&mut d, P0, "Test Saddle", &[]);
    assert_eq!((pt(&d, b), pt(&d, w)), ((Some(12), Some(3)), (Some(10), Some(8))));
    go(&mut d, P0, "Test Twin", &[b]);
    let t = token(&d, &[]);
    assert_eq!(pt(&d, t), (Some(2), Some(2)), "not copied");
    go(&mut d, P0, "Test Blink", &[b]);
    let nb = all_named(&d, "Test Bear").into_iter().find(|&o| o != t).unwrap();
    assert_eq!(pt(&d, nb), (Some(2), Some(2)), "a new object");
    d.pass_until(|g| g.turn_number() == 2);
    assert_eq!(pt(&d, w), (Some(0), Some(7)), "until end of turn");
}

/// "Whenever an opponent scries": that player's only, once each, not for scry 0; an object that
/// performed an action is judged as it last existed if it's gone.
/// CR: 701.22b, 701.22d, 701.50f
#[test]
fn keyword_action_by_whom() {
    let mut d = game(
        r#"(card "Test Scry" (cost {0}) (types sorcery) (spell (for-each p (opponents) (scry p 1)) (scry you 0)))
(card "Test Watch" (cost {0}) (types enchantment)
  (triggered (acts p (opponents) :action scry) (gain-life you 1) (lose-life p 2))
  (triggered (acts you :action scry) (gain-life you 100))
  (triggered (performs _ (and creature (controlled-by you)) :action juggle) (gain-life you 10)))
(card "Test Juggle" (cost {0}) (types sorcery)
  (spell (target t (permanents creature)) (let p (controller-of t)) (destroy t) (keyword-action p juggle t)))"#,
        vec![
            side(vec!["Test Watch", "Test Bear"], vec!["Test Scry", "Test Juggle", "Test Juggle"]),
            side(vec!["Test Wall"], vec![]),
            Spec::default(),
        ],
    );
    go(&mut d, P0, "Test Scry", &[]);
    assert_eq!([P0, P1, P2].map(|p| d.game.life(p)), [22, 18, 18]);
    let (b, w) = (named(&d, "Test Bear"), named(&d, "Test Wall"));
    go(&mut d, P0, "Test Juggle", &[w]);
    assert_eq!(d.game.life(P0), 22, "an opponent's creature");
    go(&mut d, P0, "Test Juggle", &[b]);
    assert_eq!(d.game.life(P0), 32);
}

// ---------------------------------------------------------------------------------------------
// predefined tokens

/// Predefined tokens: colorless artifacts of their subtype, N of them, none for 0 or less.
/// CR: 111.10a, 111.10b, 111.10f, 111.10g, 111.10t, 111.10v
#[test]
fn predefined_tokens() {
    for (verb, name) in [
        ("create-treasures", "Treasure"),
        ("create-food", "Food"),
        ("create-mutagens", "Mutagen"),
        ("create-blood", "Blood"),
        ("create-junk", "Junk"),
        ("create-clues", "Clue"),
    ] {
        let src = format!(
            r#"(card "Test Make" (cost {{0}}) (types sorcery) (spell ({verb} 2) ({verb} 0) ({verb} (- 1 4))))"#
        );
        let mut d = game(&src, vec![side(vec![], vec!["Test Make"]), Spec::default()]);
        go(&mut d, P0, "Test Make", &[]);
        let ts = all_named(&d, name);
        assert_eq!(ts.len(), 2, "{verb}");
        for t in ts {
            let c = d.game.chars(t).unwrap();
            assert_eq!((c.colors, c.power, c.mana_value), (0, None, 0), "{verb}");
            assert_eq!(c.types, vec![tcg_ir::CardType::Artifact], "{verb}");
            assert_eq!(c.subtypes, vec![name.to_lowercase()], "{verb}");
            assert!(object(&d, t).token && object(&d, t).controller == P0);
        }
    }
}

fn ability(d: &Driver, t: ObjectId) -> Option<Response> {
    legal(d).into_iter().find(|r| matches!(r, Response::Activate { source, .. } if *source == t))
}

/// Mutagen: {1}, {T}, sacrifice: a +1/+1 counter on target creature. Junk: exile the top card,
/// playable this turn only. Both at sorcery speed only.
/// CR: 111.10t, 111.10v
#[test]
fn mutagen_and_junk() {
    let mut d = game(
        r#"(card "Test Make" (cost {0}) (types sorcery) (spell (create-mutagens 1) (create-junk 2)))"#,
        vec![
            Spec {
                battlefield: vec!["Forest", "Test Bear"],
                hand: vec!["Test Make"],
                library: Some(vec!["Test Wall"; 10]),
                ..Spec::default()
            },
            Spec::default(),
        ],
    );
    go(&mut d, P0, "Test Make", &[]);
    let (m, j, b) = (named(&d, "Mutagen"), all_named(&d, "Junk"), named(&d, "Test Bear"));
    activate_at(&mut d, m, b);
    assert_eq!(counters(&d, b, "+1/+1"), 1);
    assert!(!on_field(&d, m), "sacrificed");
    activate(&mut d, j[0]);
    assert!(!on_field(&d, j[0]), "sacrificed");
    assert_eq!(exiled(&d), vec!["Test Wall"]);
    let x = d.game.view(Audience::Omniscient).exile[0].id;
    assert!(legal(&d).contains(&Response::Cast(x)), "playable this turn");
    assert!(ability(&d, j[1]).is_some());
    d.pass_until(|g| g.step() == Some(Step::End) && settled(g) && g.pending().is_some_and(|p| p.decider == P0));
    assert!(ability(&d, j[1]).is_none(), "not at instant speed");
    d.pass_until(|g| {
        g.turn_number() == 3 && g.step() == Some(Step::PrecombatMain) && g.pending().is_some_and(|p| p.decider == P0)
    });
    assert!(!legal(&d).contains(&Response::Cast(x)), "that turn only");
    assert!(ability(&d, j[1]).is_some());
}

/// Blood can't be activated without a card to discard; a tapped Clue can be (no {T}), a tapped Food
/// can't.
/// CR: 111.10b, 111.10f, 111.10g, 118.3
#[test]
fn blood_clue_food() {
    let mut d = game(
        r#"(card "Test Make" (cost {0}) (types sorcery)
  (spell (create-blood 1) (create-clues 1) (create-food 2)
    (tap (permanents (subtype clue)))
    (for-each f (permanents (subtype food))
      (if (= (count (permanents (and tapped (subtype food)))) 0) (tap f)))))"#,
        vec![side(vec!["Forest"; 5], vec!["Test Make"]), Spec::default()],
    );
    go(&mut d, P0, "Test Make", &[]);
    let (b, c) = (named(&d, "Blood"), named(&d, "Clue"));
    let (down, up): (Vec<_>, Vec<_>) = all_named(&d, "Food").into_iter().partition(|&f| object(&d, f).tapped);
    assert_eq!((down.len(), up.len(), hand(&d, 0)), (1, 1, 0));
    assert!(ability(&d, b).is_none(), "no card to discard");
    assert!(ability(&d, down[0]).is_none(), "tapped");
    activate(&mut d, up[0]);
    assert_eq!(d.game.life(P0), 23);
    activate(&mut d, c);
    assert_eq!(hand(&d, 0), 1, "the Clue: a card drawn");
    activate(&mut d, b);
    assert_eq!(hand(&d, 0), 1, "discarded and drew");
    assert_eq!(graveyard(&d, 0).iter().filter(|n| *n == "Plains").count(), 1);
}

/// Treasure: sacrificed for one mana of a chosen color, whatever else it's tapped for; a tapped one
/// gives none.
/// CR: 111.10a, 605.3a
#[test]
fn treasure() {
    for (tapped, color) in [(false, "B"), (false, "U"), (true, "B")] {
        let src = format!(
            r#"(card "Test Hoard" (cost {{0}}) (types sorcery) (spell (create-treasures 1) (tap (permanents artifact))))
(card "Test Hoard Up" (cost {{0}}) (types sorcery) (spell (create-treasures 1)))
(card "Test Pay" (cost {{{color}}}) (types sorcery) (spell (gain-life you 1)))"#
        );
        let hoard = if tapped { "Test Hoard" } else { "Test Hoard Up" };
        let mut d = game(&src, vec![side(vec![], vec![hoard, "Test Pay"]), Spec::default()]);
        go(&mut d, P0, hoard, &[]);
        let t = named(&d, "Treasure");
        let pay = Response::Cast(d.find(P0, "Test Pay", false));
        assert_eq!(legal(&d).contains(&pay), !tapped, "{color}");
        if tapped {
            continue;
        }
        d.answer(pay);
        play(
            &mut d,
            |d| match d.pending() {
                DecisionKind::ManaAbilities => legal(d)
                    .into_iter()
                    .find(|r| matches!(r, Response::ActivateMana { source, .. } if *source == t))
                    .or(Some(Response::Done)),
                DecisionKind::ChooseNumber { reason: Reason::ManaColor { .. }, .. } => {
                    Some(Response::Number(if color == "U" { 1 } else { 2 }))
                }
                _ => None,
            },
            settled,
        );
        assert_eq!(d.game.life(P0), 21, "{color}");
        assert!(!on_field(&d, t));
    }
}

// ---------------------------------------------------------------------------------------------
// annihilator, undying

/// Annihilator: the defending player of that attacker chooses, each instance separately, also when
/// the attacker has died.
/// CR: 702.86a, 702.86b, 802.2a
#[test]
fn annihilator() {
    let mut d = game(
        r#"(card "Test Titan" (cost {0}) (types creature) (pt 7 7) (keyword annihilator 1) (keyword annihilator 2))"#,
        vec![
            side(vec!["Test Titan"], vec!["Test Kill"]),
            side(vec!["Test Relic"; 2], vec![]),
            side(vec!["Test Relic"; 4], vec![]),
        ],
    );
    let t = named(&d, "Test Titan");
    attack(&mut d, Response::Attack { attacker: t, defender: P2 });
    play(&mut d, |_| None, stacked(2));
    d.cast(P0, "Test Kill", &[TargetChoice::Object(t)], vec![]);
    let mut deciders = Vec::new();
    play(
        &mut d,
        |d| {
            if matches!(d.pending(), DecisionKind::ChooseObject { .. }) {
                deciders.push(d.decider());
            }
            None
        },
        settled,
    );
    assert!(!on_field(&d, t), "killed in response");
    let of = |p| all_named(&d, "Test Relic").iter().filter(|&&o| d.game.chars(o).unwrap().controller == p).count();
    assert_eq!((of(P1), of(P2)), (2, 1), "1 + 2 of the defending player's");
    assert!(!deciders.is_empty() && deciders.iter().all(|&p| p == P2));
}

/// Annihilator attacking a planeswalker: its controller is the defending player, who sacrifices
/// everything when they have fewer.
/// CR: 702.86a, 508.5
#[test]
fn annihilator_at_a_planeswalker() {
    let mut d = game(
        r#"(card "Test Titan" (cost {0}) (types creature) (pt 7 7) (keyword annihilator 4))
(card "Test Walker" (cost {0}) (types planeswalker) (loyalty 5))"#,
        vec![
            side(vec!["Test Titan"], vec![]),
            side(vec!["Test Relic"], vec![]),
            side(vec!["Test Relic", "Test Walker"], vec![]),
        ],
    );
    let (t, w) = (named(&d, "Test Titan"), named(&d, "Test Walker"));
    attack(&mut d, Response::AttackPlaneswalker { attacker: t, planeswalker: w });
    rest(&mut d);
    assert_eq!(all_named(&d, "Test Relic").len(), 1);
    assert!(!on_field(&d, w));
    d.pass_until(|g| g.turn_number() > 1);
    assert_eq!([P1, P2].map(|p| d.game.life(p)), [20, 20], "it was attacking the planeswalker");
}

const UNDYING: &str = r#"
(card "Test Ghoul" (cost {0}) (types creature) (pt 2 2) (keyword undying))
(card "Test Shrink" (cost {0}) (types sorcery) (spell (target t (permanents creature)) (put-counters t -1/-1 3)))
(card "Test Twice" (cost {0}) (types creature) (pt 2 2) (keyword undying) (keyword undying))
(card "Test Wrath" (cost {0}) (types sorcery) (spell (destroy (permanents creature))))"#;

/// Undying: back under its owner's control with a counter; with a +1/+1 counter it stays dead,
/// also when -1/-1 counters kill it in the same check that would annihilate them.
/// CR: 702.93a, 704.5f, 704.5q, 704.3
#[test]
fn undying() {
    let mut d = game(
        UNDYING,
        vec![side(vec![], vec!["Test Steal", "Test Kill", "Test Shrink"]), side(vec!["Test Ghoul"], vec![])],
    );
    let g = named(&d, "Test Ghoul");
    go(&mut d, P0, "Test Steal", &[g]);
    go(&mut d, P0, "Test Kill", &[g]);
    let g = named(&d, "Test Ghoul");
    assert_eq!((d.game.chars(g).unwrap().controller, counters(&d, g, "+1/+1")), (P1, 1), "its owner's");
    go(&mut d, P0, "Test Shrink", &[g]);
    assert!(all_named(&d, "Test Ghoul").is_empty(), "it died with a +1/+1 counter on it");
}

/// Two undying creatures dying at once both return; two instances return it once, with one counter;
/// with a counter already there none; a token with undying doesn't return.
/// CR: 702.93a, 111.8
#[test]
fn undying_several() {
    let src = format!("{UNDYING}{TWIN}");
    let mut d = game(
        &src,
        vec![
            side(vec!["Test Ghoul"], vec!["Test Twin", "Test Wrath", "Test Wrath"]),
            side(vec!["Test Ghoul", "Test Twice"], vec![]),
        ],
    );
    let g = named(&d, "Test Ghoul");
    go(&mut d, P0, "Test Twin", &[g]);
    assert_eq!(all_named(&d, "Test Ghoul").len(), 3);
    go(&mut d, P0, "Test Wrath", &[]);
    let gs = all_named(&d, "Test Ghoul");
    assert_eq!(gs.len(), 2, "not the token");
    let tw = named(&d, "Test Twice");
    for o in gs.into_iter().chain([tw]) {
        assert_eq!(counters(&d, o, "+1/+1"), 1);
    }
    go(&mut d, P0, "Test Wrath", &[]);
    assert!(all_named(&d, "Test Ghoul").is_empty() && all_named(&d, "Test Twice").is_empty());
}

// ---------------------------------------------------------------------------------------------
// the rest

/// Mill more than the library holds: all of it; `as` binds the milled cards; another player's
/// library; 0 or a negative number none.
/// CR: 701.17a, 701.17b, 107.1b
#[test]
fn mill_edge_cases() {
    let mut d = game(
        r#"(card "Test Mill" (cost {0}) (types sorcery)
  (spell (for-each p (opponents) (as m (mill p 5)) (gain-life you (count m)))
    (mill you 0) (mill you (- 1 2))))"#,
        vec![
            side(vec![], vec!["Test Mill"]),
            Spec { library: Some(vec!["Test Wall"; 2]), ..Spec::default() },
            Spec { library: Some(vec!["Test Bear"; 9]), ..Spec::default() },
        ],
    );
    go(&mut d, P0, "Test Mill", &[]);
    assert_eq!((graveyard(&d, 1).len(), graveyard(&d, 2).len()), (2, 5));
    assert_eq!(d.game.life(P0), 27);
    assert_eq!(graveyard(&d, 0), vec!["Test Mill"]);
}

/// "Put the milled cards into your hand" finds them where they went (`milled-cards`): the
/// graveyard, or exile when a replacement sent them there; with or without it, the same cards.
/// CR: 701.17c, 614.1a
#[test]
fn milled_cards_are_found_where_they_went() {
    let src = r#"(card "Test Dredge" (cost {0}) (types sorcery)
  (spell (as m (mill you 3)) (move (milled-cards m creature) :to hand)))
(card "Test Rest" (cost {0}) (types enchantment)
  (static (replace (moves _ :to graveyard) (modify (to exile)))))"#;
    for rest in [false, true] {
        let mut battlefield = vec![];
        if rest {
            battlefield.push("Test Rest");
        }
        let mut d = game(
            src,
            vec![
                Spec {
                    battlefield,
                    hand: vec!["Test Dredge"],
                    library: Some(vec!["Test Bear", "Test Wall", "Test Bear", "Test Wall"]),
                    ..Spec::default()
                },
                Spec::default(),
            ],
        );
        go(&mut d, P0, "Test Dredge", &[]);
        assert_eq!(hand(&d, 0), 3, "the three creatures milled, from the {}", if rest { "exile" } else { "graveyard" });
    }
}

const CAGE: &str = r#"
(card "Test Cage" (cost {0}) (types artifact) (activated (cost (tap)) (exile-until (permanents creature))))
(card "Test Make" (cost {0}) (types sorcery)
  (spell (create-tokens 1 (token "Test Tok" (types creature) (pt 1 1)))))"#;

/// "Exile until this leaves": several, each returning under its owner's control; a token among them
/// doesn't; nothing is exiled if the source has left by then.
/// CR: 610.3, 610.3a, 111.8
#[test]
fn exile_until_several() {
    let sides = || {
        vec![
            side(vec!["Test Cage", "Test Bear"], vec!["Test Make", "Test Steal", "Test Kill"]),
            side(vec!["Test Wall"], vec![]),
            side(vec!["Test Wall"], vec![]),
        ]
    };
    let mut d = game(CAGE, sides());
    let c = named(&d, "Test Cage");
    go(&mut d, P0, "Test Make", &[]);
    let w = named(&d, "Test Wall");
    go(&mut d, P0, "Test Steal", &[w]);
    activate(&mut d, c);
    assert_eq!(d.game.battlefield().len(), 1, "all creatures exiled");
    go(&mut d, P0, "Test Kill", &[c]);
    let mut who: Vec<u8> = d.game.battlefield().iter().map(|&o| d.game.chars(o).unwrap().controller.0).collect();
    who.sort();
    assert_eq!(who, vec![0, 1, 2], "under their owners' control; not the token");
    // The source left first.
    let mut d = game(CAGE, sides());
    let c = named(&d, "Test Cage");
    d.activate(c);
    play(&mut d, |_| None, stacked(1));
    go(&mut d, P0, "Test Kill", &[c]);
    assert_eq!(d.game.battlefield().len(), 3, "nothing exiled");
}

/// A permanent that phased out hasn't left: what it exiled stays exiled.
/// CR: 702.26d, 610.3
#[test]
fn exile_until_source_phases_out() {
    let mut d = game(CAGE, vec![side(vec!["Test Cage"], vec!["Test Fade"]), side(vec!["Test Bear"], vec![])]);
    let c = named(&d, "Test Cage");
    activate(&mut d, c);
    go(&mut d, P0, "Test Fade", &[c]);
    assert_eq!(exiled(&d), vec!["Test Bear"]);
}

/// Cards linked by two uses are all read; one that left exile isn't, even if it comes back.
/// CR: 607.2a, 400.7
#[test]
fn exile_linked_several() {
    let mut d = game(
        r#"(card "Test Box" (cost {0}) (types artifact)
  (triggered (enters x creature) (exile-linked x))
  (activated (cost) (gain-life you (count (linked)))))
(card "Test Return" (cost {0}) (types sorcery)
  (spell (as h (move (objects exile (subtype wall)) :to hand)) (exile h)))"#,
        vec![side(vec!["Test Box"], vec!["Test Bear", "Test Wall", "Test Return"]), Spec::default()],
    );
    let b = named(&d, "Test Box");
    go(&mut d, P0, "Test Bear", &[]);
    go(&mut d, P0, "Test Wall", &[]);
    assert_eq!(exiled(&d).len(), 2);
    activate(&mut d, b);
    assert_eq!(d.game.life(P0), 22);
    go(&mut d, P0, "Test Return", &[]);
    assert_eq!(exiled(&d).len(), 2);
    activate(&mut d, b);
    assert_eq!(d.game.life(P0), 23, "only the Bear is linked");
}

/// Extra turns: the one created last is taken first; one for a player who has left isn't taken.
/// CR: 500.7, 800.4a
#[test]
fn extra_turns_last_first() {
    let mut d = game(
        r#"(card "Test Time" (cost {0}) (types sorcery)
  (spell (extra-turn you) (for-each p (opponents) (extra-turn p))))
(card "Test Doom" (cost {0}) (types instant) (spell (target p (players)) (lose-life p 20)))"#,
        vec![side(vec![], vec!["Test Time", "Test Doom"]), Spec::default(), Spec::default()],
    );
    go(&mut d, P0, "Test Time", &[]);
    go_at(&mut d, "Test Doom", P1);
    let mut order = Vec::new();
    for t in 2..=5 {
        d.pass_until(|g| g.turn_number() == t);
        order.push(d.game.active_player());
    }
    // P2's (created last), P0's, then the normal order: P2, P0.
    assert_eq!(order, vec![P2, P0, P2, P0]);
}

/// Sacrificing several: each by its controller, to its owner's graveyard, all at once.
/// CR: 701.21a, 404.2
#[test]
fn sacrifice_several() {
    let mut d = game(
        r#"(card "Test Edict" (cost {0}) (types sorcery) (spell (sacrifice (permanents creature))))
(card "Test Watch" (cost {0}) (types creature) (pt 1 1)
  (triggered (dies _ (and creature (controlled-by you))) (gain-life you 1)))"#,
        vec![side(vec!["Test Watch"], vec!["Test Steal", "Test Edict"]), side(vec!["Test Bear", "Test Wall"], vec![])],
    );
    let b = named(&d, "Test Bear");
    go(&mut d, P0, "Test Steal", &[b]);
    go(&mut d, P0, "Test Edict", &[]);
    assert_eq!(d.game.life(P0), 22, "the Watch and the stolen Bear, seen dying together");
    assert_eq!(graveyard(&d, 1).len(), 2);
}

/// "Becomes tapped" once per permanent that was untapped; tapping a tapped one is no event.
/// CR: 701.26a, 603.2
#[test]
fn tap_several() {
    let mut d = game(
        r#"(card "Test Tap" (cost {0}) (types sorcery) (spell (tap (permanents creature))))
(card "Test Watch" (cost {0}) (types enchantment) (triggered (becomes-tapped _ creature) (gain-life you 1)))"#,
        vec![
            side(vec!["Test Watch", "Test Bear", "Test Wall"], vec!["Test Tap", "Test Tap"]),
            side(vec!["Test Bear"], vec![]),
        ],
    );
    go(&mut d, P0, "Test Tap", &[]);
    assert_eq!(d.game.life(P0), 23);
    go(&mut d, P0, "Test Tap", &[]);
    assert_eq!(d.game.life(P0), 23);
}

/// The monarch leaves the game: the active player becomes the monarch.
/// CR: 726.4
#[test]
fn monarch_leaves() {
    let mut d = game(
        r#"(card "Test Crown" (cost {0}) (types sorcery) (spell (target p (players)) (become-monarch p)))
(card "Test Doom" (cost {0}) (types instant) (spell (target p (players)) (lose-life p 20)))"#,
        vec![side(vec![], vec!["Test Crown", "Test Doom"]), Spec::default(), Spec::default()],
    );
    go_at(&mut d, "Test Crown", P2);
    assert_eq!(d.game.monarch(), Some(P2));
    go_at(&mut d, "Test Doom", P2);
    assert_eq!(d.game.monarch(), Some(P0));
}

/// Scry with fewer cards than asked looks at those, and is a scry.
/// CR: 701.22a, 701.22d
#[test]
fn scry_a_short_library() {
    let mut d = game(
        r#"(card "Test Scry" (cost {0}) (types sorcery) (spell (scry you 3)))
(card "Test Watch" (cost {0}) (types enchantment) (triggered (acts you :action scry) (gain-life you 1)))"#,
        vec![
            Spec {
                battlefield: vec!["Test Watch"],
                hand: vec!["Test Scry"],
                library: Some(vec!["Test Bear", "Test Bear"]),
                ..Spec::default()
            },
            Spec::default(),
        ],
    );
    let before = d.game.view(Audience::Omniscient).players[0].library;
    go(&mut d, P0, "Test Scry", &[]);
    assert_eq!(d.game.life(P0), 21);
    assert_eq!(d.game.view(Audience::Omniscient).players[0].library, before);
}

/// Exchanging control: nothing if one of the two has phased out.
/// CR: 701.12a, 702.26b
#[test]
fn exchange_control_with_a_phased_out_permanent() {
    let mut d = game(
        r#"(card "Test Swap" (cost {0}) (types sorcery)
  (spell (target a (permanents creature)) (target b (permanents creature)) (phase-out b) (exchange-control a b)))"#,
        vec![side(vec!["Test Bear"], vec!["Test Swap"]), side(vec!["Test Wall"], vec![])],
    );
    let (b, w) = (named(&d, "Test Bear"), named(&d, "Test Wall"));
    go(&mut d, P0, "Test Swap", &[b, w]);
    assert_eq!(d.game.chars(b).unwrap().controller, P0, "no exchange");
}
