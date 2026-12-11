//! Gap round 7 (phase 2): shield and finality counters, renown, replicate, retrace, "blocks if able", combat
//! damage by toughness, skipped steps, "can't play lands", and loyalty costs of −X.

use tcg_harness::{Driver, P0, P1, Spec, scenario_with_n};
use tcg_kernel::*;

fn compile(src: &str) -> Result<Vec<tcg_ir::CardDef>, String> {
    let prelude = tcg_lang::load_prelude(&std::fs::read_to_string("../../cards/prelude.card").unwrap()).unwrap();
    tcg_lang::compile_source(src, &prelude)
        .map_err(|errors| errors.iter().map(|e| e.message.as_str()).collect::<Vec<_>>().join("\n"))
}

const CARDS: &str = r#"
(card "Test Bear" (cost {0}) (types creature) (subtypes bear) (pt 2 2))
(card "Test Wall" (cost {0}) (types creature) (pt 1 4))
(card "Test Rock" (cost {0}) (types artifact) (activated (cost (tap)) (add-mana you {C})))

(card "Test Shield" (cost {0}) (types sorcery) (spell (put-counters (permanents creature) shield 2)))
(card "Test Finality" (cost {0}) (types sorcery) (spell (put-counters (permanents creature) finality 1)))
(card "Test Wrath" (cost {0}) (types sorcery) (spell (destroy (permanents creature))))
(card "Test Quake" (cost {0}) (types sorcery) (spell (for-each c (permanents creature) (damage this 3 c))))
(card "Test Wither" (cost {0}) (types sorcery)
  (spell (effect :end-of-turn (affect (permanents creature) (modify-pt -9 -9)))))
(card "Test Edict" (cost {0}) (types sorcery) (spell (sacrifice (permanents creature))))
(card "Test Humble" (cost {0}) (types enchantment) (static (affect (permanents creature) (lose-all-abilities))))
(card "Test Leyline" (cost {0}) (types enchantment) (static (affect (players) (damage-cant-be-prevented))))
(card "Test Bounce" (cost {0}) (types sorcery) (spell (move (permanents creature) :to hand)))
(card "Test Mourner" (cost {0}) (types enchantment) (triggered (dies _ creature) (gain-life you 10)))

(card "Test Squire" (cost {0}) (types creature) (pt 1 1) (keyword renown 2)
  (triggered (performs _ (is this) :action renown) (gain-life you 100)))

(card "Test Echo" (cost {1}) (types sorcery) (keyword replicate (cost {1})) (spell (gain-life you 1)))
(card "Test Silence" (cost {0}) (types enchantment)
  (triggered (casts s sorcery :by you) (counter s)))

(card "Test Again" (cost {1}) (types sorcery) (keyword retrace) (spell (gain-life you 7)))
(card "Test Memory" (cost {0}) (types enchantment)
  (static (affect (cards-in you graveyard creature) (add-ability (keyword retrace)))))

(card "Test Guard" (cost {0}) (types creature) (pt 0 9) (static (affect this (must-block))))
(card "Test Sneak" (cost {0}) (types creature) (pt 2 2) (keyword menace))
(card "Test Bird" (cost {0}) (types creature) (pt 1 1) (keyword flying))

(card "Test Formation" (cost {0}) (types enchantment)
  (static (affect (permanents (and creature (controlled-by you))) (damage-by-toughness))))

(card "Test No Draw" (cost {0}) (types enchantment) (static (affect you (skip-step draw))))
(card "Test No Untap" (cost {0}) (types enchantment) (static (affect (players) (skip-step untap))))
(card "Test No Upkeep" (cost {0}) (types enchantment) (static (affect (players) (skip-step upkeep))))
(card "Test Skip Once" (cost {0}) (types sorcery)
  (spell (effect :end-of-turn (affect (players) (skip-step draw)))))
(card "Test Upkeeper" (cost {0}) (types enchantment) (triggered (step-begins upkeep) (gain-life you 1)))

(card "Test Drought" (cost {0}) (types enchantment) (static (affect (players) (cant-play-lands))))
(card "Test Seal" (cost {0}) (types enchantment)
  (static (affect (players) (cant-play-lands (in-zone graveyard)))))
(card "Test Crucible" (cost {0}) (types artifact)
  (static (affect (cards-in you graveyard land) (may-play :lands))))

(card "Test Returner" (cost {0}) (types creature) (pt 1 1)
  (static :zone graveyard (affect this (may-cast :from graveyard :as own-permission)))
  (static (replace (enters _ (is this)) :if (holds this (cast-via own-permission))
    (modify (with-counters finality 1)))))
(card "Test Bargain" (cost {0}) (types enchantment)
  (static (affect you (alternative-cost creature (cost (pay-life 3)) :as life))))
(card "Test Discount" (cost {0}) (types enchantment)
  (static :zone battlefield (affect (cards-in you graveyard sorcery) (may-cast :from graveyard :as discount)))
  (static (cost-reduction (and spell (controlled-by you) (cast-via discount)) 4)))
(card "Test Costly" (cost {4}) (types sorcery) (spell (gain-life you 1)))

(card "Test Walker" (cost {0}) (types planeswalker) (subtypes test) (loyalty 4)
  (loyalty-ability -X (gain-life you x)))
(card "Test Raiser" (cost {0}) (types planeswalker) (subtypes test) (loyalty 4)
  (loyalty-ability -X (target c (cards-in you graveyard (and creature (mana-value = x))))
    (move c :to battlefield)))
(card "Test Two" (cost {2}) (types creature) (pt 2 2))
(card "Test Five" (cost {5}) (types creature) (pt 5 5))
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

/// Go on until P0's priority with an empty stack: what `number` says to a choice of a number, else the first
/// legal answer, taking mana while it is offered.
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

fn game(battlefield: Vec<&'static str>, hand: Vec<&'static str>, graveyard: Vec<&'static str>) -> Driver {
    against(battlefield, hand, graveyard, vec![])
}

/// A three-player game: P0's permanents, hand and graveyard, and P1's permanents.
fn against(
    battlefield: Vec<&'static str>,
    hand: Vec<&'static str>,
    graveyard: Vec<&'static str>,
    theirs: Vec<&'static str>,
) -> Driver {
    // (The seven cards drawn at the start are from the library: no lands.)
    let p0 = Spec { hand, battlefield, graveyard, library: Some(vec!["Test Bear"; 30]), ..Spec::default() };
    let p1 = Spec { battlefield: theirs, ..Spec::default() };
    scenario_with_n(compile(CARDS).unwrap(), vec![p0, p1, Spec::default()], Options::default())
}

/// Cast a card of P0's hand, answering numbers with `number`; the life P0 gained once all has resolved.
fn cast_with(d: &mut Driver, name: &str, number: u32) -> i64 {
    let before = view(d).players[0].life;
    let o = d.find(P0, name, false);
    d.answer(Response::Cast(o));
    settle_with(d, number);
    view(d).players[0].life - before
}

fn cast(d: &mut Driver, name: &str) -> i64 {
    cast_with(d, name, 0)
}

/// How many creatures there are, and the counters of this kind on the first.
fn creatures(d: &Driver, kind: &str) -> (usize, u32) {
    let v = view(d);
    let c: Vec<_> = v.battlefield.iter().filter(|o| o.power.is_some()).collect();
    let n = c.first().and_then(|o| o.counters.iter().find(|x| x.0 == kind)).map_or(0, |x| x.1);
    (c.len(), n)
}

fn graveyard(d: &Driver) -> Vec<String> {
    view(d).players[0].graveyard.iter().map(|o| name_of(d, o)).collect()
}

fn declaring(g: &Game, k: DeclareKind) -> bool {
    g.pending().is_some_and(|p| p.kind == DecisionKind::Declare(k))
}

/// P0 attacks P1 with these creatures.
fn attack(d: &mut Driver, names: &[&str]) -> Vec<ObjectId> {
    d.pass_until(|g| g.active_player() == P0 && declaring(g, DeclareKind::Attackers));
    let ids: Vec<ObjectId> = names.iter().map(|n| d.find(P0, n, true)).collect();
    for &attacker in &ids {
        d.answer(Response::Attack { attacker, defender: P1 });
    }
    if legal(d).contains(&Response::Done) {
        d.answer(Response::Done);
    }
    ids
}

// ---------------------------------------------------------------------------------------------
// Shield counters (122.1c)

/// Each destruction by an effect takes one counter instead.
/// CR: 122.1c, 614.6
#[test]
fn a_shield_counter_is_removed_instead_of_a_destruction() {
    let mut d = game(vec!["Test Bear"], vec!["Test Shield", "Test Wrath", "Test Wrath", "Test Wrath"], vec![]);
    cast(&mut d, "Test Shield");
    cast(&mut d, "Test Wrath");
    assert_eq!(creatures(&d, "shield"), (1, 1));
    cast(&mut d, "Test Wrath");
    assert_eq!(creatures(&d, "shield"), (1, 0));
    cast(&mut d, "Test Wrath");
    assert_eq!(creatures(&d, "shield"), (0, 0));
}

/// Damage is prevented and a counter removed; the counter protects a permanent with no abilities.
/// CR: 122.1c, 615.5
#[test]
fn a_shield_counter_prevents_damage() {
    let mut d = game(vec!["Test Bear"], vec!["Test Shield", "Test Humble", "Test Quake"], vec![]);
    cast(&mut d, "Test Shield");
    cast(&mut d, "Test Humble");
    cast(&mut d, "Test Quake");
    assert_eq!(creatures(&d, "shield"), (1, 1));
    assert!(view(&d).battlefield.iter().all(|o| o.damage == 0));
}

/// Damage that can't be prevented is dealt, a counter is removed still, and the lethal damage destroys it: a
/// state-based action isn't an effect.
/// CR: 122.1c, 615.12, 704.5g
#[test]
fn a_shield_counter_doesnt_stop_lethal_damage_marked() {
    let mut d = game(vec!["Test Wall", "Test Leyline"], vec!["Test Shield", "Test Quake", "Test Quake"], vec![]);
    cast(&mut d, "Test Shield");
    cast(&mut d, "Test Quake");
    assert_eq!(creatures(&d, "shield"), (1, 1));
    assert!(view(&d).battlefield.iter().any(|o| o.damage == 3));
    cast(&mut d, "Test Quake");
    assert_eq!(creatures(&d, "shield"), (0, 0));
    let mut d = game(vec!["Test Bear", "Test Leyline"], vec!["Test Shield", "Test Quake"], vec![]);
    cast(&mut d, "Test Shield");
    cast(&mut d, "Test Quake");
    assert_eq!(creatures(&d, "shield"), (0, 0), "a second counter doesn't save it");
}

/// Neither 0 toughness nor a sacrifice is a destruction.
/// CR: 122.1c, 704.5f, 701.21a
#[test]
fn a_shield_counter_stops_only_destruction() {
    for spell in ["Test Wither", "Test Edict"] {
        let mut d = game(vec!["Test Bear"], vec!["Test Shield", spell], vec![]);
        cast(&mut d, "Test Shield");
        cast(&mut d, spell);
        assert_eq!(creatures(&d, "shield"), (0, 0), "{spell}");
    }
}

// ---------------------------------------------------------------------------------------------
// Finality counters (122.1h)

/// Exiled instead of put into the graveyard, whatever puts it there: it doesn't die.
/// CR: 122.1h, 700.4
#[test]
fn a_finality_counter_exiles_what_would_die() {
    for spell in ["Test Wrath", "Test Edict", "Test Quake", "Test Wither"] {
        let hand = vec!["Test Finality", "Test Humble", spell];
        let mut d = game(vec!["Test Bear", "Test Mourner"], hand, vec![]);
        cast(&mut d, "Test Finality");
        cast(&mut d, "Test Humble");
        assert_eq!(cast(&mut d, spell), 0, "{spell}");
        assert_eq!((creatures(&d, "").0, view(&d).exile.len()), (0, 1), "{spell}");
    }
}

/// It stops nothing else, and the card that comes back has none.
/// CR: 122.1h, 122.2
#[test]
fn a_finality_counter_lets_it_return_to_hand() {
    let mut d = game(vec!["Test Bear"], vec!["Test Finality", "Test Bounce", "Test Wrath"], vec![]);
    cast(&mut d, "Test Finality");
    cast(&mut d, "Test Bounce");
    cast(&mut d, "Test Bear");
    cast(&mut d, "Test Wrath");
    assert!(graveyard(&d).contains(&"Test Bear".to_string()));
}

// ---------------------------------------------------------------------------------------------
// Renown (702.112)

/// Combat damage to a player: the counters, once; it becomes renowned, once.
/// CR: 702.112a, 702.112b
#[test]
fn renown_happens_once() {
    let mut d = game(vec!["Test Squire"], vec![], vec![]);
    for _ in 0..2 {
        attack(&mut d, &["Test Squire"]);
        d.pass_until(|g| g.active_player() == P1);
    }
    let v = view(&d);
    assert_eq!(creatures(&d, "+1/+1"), (1, 2));
    assert_eq!((v.players[0].life, v.players[1].life), (120, 20 - 1 - 3));
}

// ---------------------------------------------------------------------------------------------
// Replicate (702.56)

/// Paid twice: two copies beside the spell.
/// CR: 702.56a
#[test]
fn replicate_copies_for_each_time_it_was_paid() {
    for (paid, gained) in [(0, 1), (1, 2), (2, 3)] {
        let mut d = game(vec!["Test Rock"; 3], vec!["Test Echo"], vec![]);
        assert_eq!(cast_with(&mut d, "Test Echo", paid), gained, "{paid} times");
    }
}

/// The spell countered before its replicate ability resolves is copied as it last existed.
/// CR: 702.56a, 608.2h
#[test]
fn replicate_copies_a_spell_that_left_the_stack() {
    let mut gains = Vec::new();
    for first in [0, 1] {
        let mut d = game(vec!["Test Rock", "Test Rock", "Test Silence"], vec!["Test Echo"], vec![]);
        let before = view(&d).players[0].life;
        let o = d.find(P0, "Test Echo", false);
        d.answer(Response::Cast(o));
        while !matches!(d.pending(), DecisionKind::ChooseNumber { reason: Reason::TriggerOrder { .. }, .. }) {
            match d.pending() {
                DecisionKind::ChooseNumber { .. } => d.answer(Response::Number(1)),
                _ => {
                    let l = legal(&d);
                    d.answer(l[0].clone());
                }
            }
        }
        settle_with(&mut d, first);
        gains.push(view(&d).players[0].life - before);
    }
    assert_eq!(gains, [1, 1], "the copy resolves, the spell is countered, in either order");
}

// ---------------------------------------------------------------------------------------------
// Retrace (702.81)

/// Cast from the graveyard for its mana cost and a land card discarded; it goes back there, to be cast again.
/// CR: 702.81a, 601.2f
#[test]
fn retrace_discards_a_land() {
    let mut d = game(vec!["Test Rock"; 2], vec!["Plains", "Test Bear"], vec!["Test Again"]);
    let card = view(&d).players[0].graveyard[0].id;
    d.answer(Response::Cast(card));
    settle_with(&mut d, 0);
    assert_eq!(view(&d).players[0].life, 27);
    assert_eq!(graveyard(&d), ["Plains", "Test Again"]);
    let card = view(&d).players[0].graveyard[1].id;
    assert!(!legal(&d).contains(&Response::Cast(card)), "no land card left to discard");
}

/// Not without the mana; and cast from the hand, nothing is discarded.
/// CR: 702.81a
#[test]
fn retrace_is_only_for_the_graveyard() {
    let d = game(vec![], vec!["Plains"], vec!["Test Again"]);
    let card = view(&d).players[0].graveyard[0].id;
    assert!(!legal(&d).contains(&Response::Cast(card)));
    let mut d = game(vec!["Test Rock"], vec!["Plains", "Test Again"], vec![]);
    assert_eq!(cast(&mut d, "Test Again"), 7);
    assert_eq!(graveyard(&d), ["Test Again"]);
}

/// Given by an effect to cards in a graveyard, it works the same.
/// CR: 702.81a
#[test]
fn retrace_can_be_granted() {
    let mut d = game(vec!["Test Memory"], vec!["Plains"], vec!["Test Bear"]);
    let card = view(&d).players[0].graveyard[0].id;
    d.answer(Response::Cast(card));
    settle_with(&mut d, 0);
    assert_eq!((creatures(&d, "").0, graveyard(&d)), (1, vec!["Plains".to_string()]));
}

/// "You may cast this card from your graveyard. If you do, it enters with a finality counter on it": the
/// permission is known of the permanent, also when the spell is cast for another effect's alternative cost, and
/// not of one cast from the hand.
/// CR: 601.3, 118.9
#[test]
fn a_named_permission_is_remembered() {
    let from_graveyard = |battlefield, way| {
        let mut d = game(battlefield, vec![], vec!["Test Returner"]);
        let card = view(&d).players[0].graveyard[0].id;
        d.answer(Response::Cast(card));
        settle_with(&mut d, way);
        (creatures(&d, "finality"), view(&d).players[0].life)
    };
    assert_eq!(from_graveyard(vec![], 0), ((1, 1), 20));
    assert_eq!(from_graveyard(vec!["Test Bargain"], 1), ((1, 1), 17));
    let mut d = game(vec![], vec!["Test Returner"], vec![]);
    cast(&mut d, "Test Returner");
    assert_eq!(creatures(&d, "finality"), (1, 0));
}

/// "Spells you cast this way cost {4} less": the permission is known while the cost is judged and determined.
/// CR: 601.2f, 601.3
#[test]
fn a_named_permission_is_priced() {
    let mut d = game(vec!["Test Discount"], vec!["Test Costly"], vec!["Test Costly"]);
    let (hand, card) = (d.find(P0, "Test Costly", false), view(&d).players[0].graveyard[0].id);
    assert!(!legal(&d).contains(&Response::Cast(hand)), "{{4}} from the hand");
    d.answer(Response::Cast(card));
    settle_with(&mut d, 0);
    assert_eq!(view(&d).players[0].life, 21);
}

/// A back face's, an Adventure's and a split card's halves' names may be chosen, never both halves as one.
/// CR: 201.4b, 201.4d, 201.4f
#[test]
fn names_of_other_faces_can_be_chosen() {
    let src = r#"
      (card "Test Left // Test Right"
        (oracle-id "00000000-0000-0000-0000-000000000001")
        (half "Test Left" (cost {1}) (types instant) (spell (draw you 1)))
        (half "Test Right" (cost {1}) (types sorcery) (spell (draw you 1))))
      (card "Test Front" (oracle-id "00000000-0000-0000-0000-000000000002") (cost {1}) (types creature) (pt 1 1)
        (back-face "Test Back" (types land)))
      (card "Test Giant" (oracle-id "00000000-0000-0000-0000-000000000003") (cost {1}) (types creature) (pt 1 1)
        (adventure "Test Stomp" (cost {1}) (types instant) (subtypes adventure) (spell (draw you 1))))"#;
    let d = scenario_with_n(compile(src).unwrap(), vec![Spec::default(), Spec::default()], Options::default());
    let db = d.game.db();
    let names: Vec<&str> =
        db.nameable().map(|c| db.get(c).unwrap().name.as_str()).filter(|n| n.starts_with("Test ")).collect();
    assert_eq!(names, ["Test Left", "Test Right", "Test Front", "Test Back", "Test Giant", "Test Stomp"]);
}

// ---------------------------------------------------------------------------------------------
// "Blocks each combat if able" (509.1c)

/// P1's declaration against these attackers: their ids.
fn blocked_by(theirs: Vec<&'static str>, attackers: Vec<&'static str>) -> (Driver, Vec<ObjectId>) {
    let mut d = against(attackers.clone(), vec![], vec![], theirs);
    let ids = attack(&mut d, &attackers);
    d.pass_until(|g| declaring(g, DeclareKind::Blockers) || g.step() == Some(Step::CombatDamage));
    (d, ids)
}

/// It must block one attacker or another; which is its controller's choice.
/// CR: 509.1c
#[test]
fn it_blocks_some_attacker() {
    let (mut d, a) = blocked_by(vec!["Test Guard", "Test Bear"], vec!["Test Wall", "Test Squire"]);
    let guard = d.find(P1, "Test Guard", true);
    assert!(!legal(&d).contains(&Response::Done));
    for &attacker in &a {
        assert!(legal(&d).contains(&Response::Block { blocker: guard, attacker }));
    }
    d.answer(Response::Block { blocker: guard, attacker: a[1] });
    assert!(legal(&d).contains(&Response::Done));
}

/// If able: not what it can't block.
/// CR: 509.1c, 702.9b
#[test]
fn it_isnt_required_to_block_what_it_cant() {
    let (d, _) = blocked_by(vec!["Test Guard", "Test Bird"], vec!["Test Bird"]);
    assert!(legal(&d).contains(&Response::Done));
}

/// The rule's example: with an attacker with menace, the other creature must block too.
/// CR: 509.1c, 702.111b
#[test]
fn against_menace_another_must_help() {
    let (mut d, a) = blocked_by(vec!["Test Guard", "Test Bear"], vec!["Test Sneak"]);
    let (guard, bear) = (d.find(P1, "Test Guard", true), d.find(P1, "Test Bear", true));
    assert!(!legal(&d).contains(&Response::Done));
    d.answer(Response::Block { blocker: guard, attacker: a[0] });
    assert!(!legal(&d).contains(&Response::Done));
    d.answer(Response::Block { blocker: bear, attacker: a[0] });
    assert!(!declaring(&d.game, DeclareKind::Blockers), "nothing more to declare");
    // Alone, it can't block it: there is nothing to declare.
    let (d, _) = blocked_by(vec!["Test Guard"], vec!["Test Sneak"]);
    assert!(!declaring(&d.game, DeclareKind::Blockers));
}

/// With another attacker it could block, that one or the one with menace (and then with help).
/// CR: 509.1c, 702.111b
#[test]
fn a_constrained_and_a_free_attacker() {
    let (mut d, a) = blocked_by(vec!["Test Guard", "Test Bear"], vec!["Test Sneak", "Test Wall"]);
    let (guard, bear) = (d.find(P1, "Test Guard", true), d.find(P1, "Test Bear", true));
    assert!(!legal(&d).contains(&Response::Done));
    assert!(legal(&d).contains(&Response::Block { blocker: guard, attacker: a[0] }));
    d.answer(Response::Block { blocker: guard, attacker: a[1] });
    assert!(legal(&d).contains(&Response::Done));
    assert!(!legal(&d).contains(&Response::Block { blocker: bear, attacker: a[0] }), "menace");
    // The bear blocks the other one: the guard can't be left out, nor block the one with menace alone.
    let (mut d, a) = blocked_by(vec!["Test Guard", "Test Bear"], vec!["Test Sneak", "Test Wall"]);
    let (guard, bear) = (d.find(P1, "Test Guard", true), d.find(P1, "Test Bear", true));
    d.answer(Response::Block { blocker: bear, attacker: a[1] });
    let l = legal(&d);
    assert!(!l.contains(&Response::Done));
    assert!(!l.contains(&Response::Block { blocker: guard, attacker: a[0] }));
    assert!(l.contains(&Response::Block { blocker: guard, attacker: a[1] }));
}

// ---------------------------------------------------------------------------------------------
// Combat damage by toughness (510.1a)

/// Attacking and blocking, while its power stays what it is; only its controller's creatures here.
/// CR: 510.1a
#[test]
fn combat_damage_equal_to_toughness() {
    let mut d = game(vec!["Test Wall", "Test Formation"], vec![], vec![]);
    attack(&mut d, &["Test Wall"]);
    d.pass_until(|g| g.active_player() == P1);
    assert_eq!(view(&d).players[1].life, 16);
    assert!(view(&d).battlefield.iter().any(|o| (o.power, o.toughness) == (Some(1), Some(4))));
    let (mut d, a) = blocked_by(vec!["Test Wall", "Test Formation"], vec!["Test Wall"]);
    let blocker = d.find(P1, "Test Wall", true);
    d.answer(Response::Block { blocker, attacker: a[0] });
    d.pass_until(|g| g.step() == Some(Step::PostcombatMain));
    let v = view(&d);
    assert_eq!(
        v.battlefield.iter().filter(|o| o.power.is_some()).map(|o| (o.id, o.damage)).collect::<Vec<_>>(),
        [(blocker, 1)]
    );
}

// ---------------------------------------------------------------------------------------------
// Skipped steps (614.10, 500.11)

fn to_turn(d: &mut Driver, n: u32) {
    d.pass_until(|g| {
        g.view(Audience::Omniscient).turn == n
            && g.step() == Some(Step::PrecombatMain)
            && matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Priority))
    });
}

/// Its controller draws nothing for the turn; the others do.
/// CR: 614.10, 504.1
#[test]
fn the_draw_step_is_skipped() {
    let mut d = game(vec!["Test No Draw"], vec![], vec![]);
    let hands = |d: &Driver| view(d).players.iter().map(|p| p.hand.len()).collect::<Vec<_>>();
    assert_eq!(hands(&d), [7, 7, 7]);
    to_turn(&mut d, 4);
    assert_eq!((hands(&d)[0], view(&d).players[0].library), (7, 23));
    assert_eq!((view(&d).players[1].library, view(&d).players[2].library), (22, 22));
}

/// Nothing untaps, and nothing triggers at the beginning of an upkeep there isn't.
/// CR: 614.10, 500.11, 502.3, 503.1a
#[test]
fn the_untap_and_upkeep_steps_are_skipped() {
    let mut d = game(vec!["Test No Untap", "Test Squire"], vec![], vec![]);
    attack(&mut d, &["Test Squire"]);
    to_turn(&mut d, 4);
    assert!(view(&d).battlefield.iter().any(|o| o.power.is_some() && o.tapped));
    let mut d = game(vec!["Test No Upkeep", "Test Upkeeper"], vec![], vec![]);
    to_turn(&mut d, 4);
    assert_eq!(view(&d).players[0].life, 20);
}

/// For this turn only: a draw step already over isn't skipped later.
/// CR: 614.10, 514.2
#[test]
fn a_skip_for_the_turn_ends_with_it() {
    let mut d = game(vec![], vec!["Test Skip Once"], vec![]);
    cast(&mut d, "Test Skip Once");
    to_turn(&mut d, 2);
    assert_eq!(view(&d).players[1].hand.len(), 8);
}

// ---------------------------------------------------------------------------------------------
// "Can't play lands" (305.1)

/// No land from the hand; the reason is told.
/// CR: 305.1, 101.2
#[test]
fn lands_cant_be_played() {
    let d = game(vec![], vec!["Plains"], vec![]);
    let land = d.find(P0, "Plains", false);
    assert!(legal(&d).contains(&Response::PlayLand(land)));
    let d = game(vec!["Test Drought"], vec!["Plains"], vec![]);
    let land = d.find(P0, "Plains", false);
    assert!(!legal(&d).contains(&Response::PlayLand(land)));
    assert_eq!(d.game.unplayable(P0, land).map(|u| u.rule()), Some("101.2"));
}

/// Only those from a graveyard.
/// CR: 305.1, 101.2
#[test]
fn lands_cant_be_played_from_a_graveyard() {
    let plays = |battlefield| {
        let d = game(battlefield, vec!["Plains"], vec!["Forest"]);
        legal(&d).iter().filter(|r| matches!(r, Response::PlayLand(_))).count()
    };
    assert_eq!(plays(vec!["Test Crucible"]), 2);
    assert_eq!(plays(vec!["Test Crucible", "Test Seal"]), 1);
}

// ---------------------------------------------------------------------------------------------
// Loyalty −X (606.4)

/// X is announced, at most the loyalty there is, and read by the ability.
/// CR: 606.4, 107.3a, 107.3c
#[test]
fn loyalty_minus_x() {
    for (x, gained, left) in [(0, 0, 4), (3, 3, 1), (99, 4, 0)] {
        let mut d = game(vec!["Test Walker"], vec![], vec![]);
        let walker = d.find(P0, "Test Walker", true);
        d.activate(walker);
        settle_with(&mut d, x);
        let v = view(&d);
        let loyalty = v.battlefield.iter().find(|o| o.id == walker).map_or(0, |o| o.counters[0].1);
        assert_eq!((v.players[0].life - 20, loyalty), (gained, left), "X = {x}");
        // 606.3: once a turn.
        assert!(!legal(&d).iter().any(|r| matches!(r, Response::Activate { .. })));
    }
}

/// "−X: Return target creature card with mana value X": offered when some X the loyalty allows has a target,
/// and not when none has (a card of mana value 5 for a loyalty of 4).
/// CR: 602.2b, 601.2c, 606.4
#[test]
fn loyalty_minus_x_reads_x_in_its_target() {
    let start = |card| {
        let mut d = game(vec![], vec!["Test Raiser"], vec![card]);
        cast(&mut d, "Test Raiser");
        d
    };
    let activation = |d: &Driver| legal(d).into_iter().find(|r| matches!(r, Response::Activate { .. }));
    assert_eq!(activation(&start("Test Five")), None);
    let mut d = start("Test Two");
    let act = activation(&d).expect("X = 2 has a target");
    d.answer(act);
    settle_with(&mut d, 2);
    assert_eq!(creatures(&d, "").0, 1);
    let v = view(&d);
    assert_eq!(v.battlefield.iter().find(|o| !o.counters.is_empty()).map(|o| o.counters[0].1), Some(2));
}

/// "Toughness greater than its power", "total power and toughness 4 or less": each creature is compared with itself, in
/// a set and in a trigger's pattern.
/// CR: 208.1
#[test]
fn a_creature_is_compared_with_itself() {
    let src = r#"
      (card "Test Bear" (cost {0}) (types creature) (pt 2 2))
      (card "Test Wall" (cost {0}) (types creature) (pt 1 4))
      (card "Test Cull" (cost {0}) (types sorcery)
        (spell (destroy (permanents (and creature (toughness > (power it)))))))
      (card "Test Trim" (cost {0}) (types sorcery)
        (spell (destroy (permanents (and creature (toughness <= (- 4 (power it))))))))
      (card "Test Stout" (cost {0}) (types enchantment)
        (triggered (enters _ (and creature (toughness > (power it)))) (gain-life you 5)))"#;
    let start = |hand: Vec<&'static str>, battlefield: Vec<&'static str>| {
        let p0 = Spec { hand, battlefield, ..Spec::default() };
        scenario_with_n(compile(src).unwrap(), vec![p0, Spec::default(), Spec::default()], Options::default())
    };
    for (spell, dead) in [("Test Cull", "Test Wall"), ("Test Trim", "Test Bear")] {
        let mut d = start(vec![spell], vec!["Test Bear", "Test Wall"]);
        cast(&mut d, spell);
        let gone = graveyard(&d);
        assert!(gone.contains(&dead.to_string()) && gone.len() == 2, "{spell}: {gone:?}");
    }
    let mut d = start(vec!["Test Bear", "Test Wall"], vec!["Test Stout"]);
    assert_eq!((cast(&mut d, "Test Bear"), cast(&mut d, "Test Wall")), (0, 5));
}

/// "Lands can't enter the battlefield", and a creature spell that would enter as a copy of a land creature: it is
/// put into its owner's graveyard. (It stayed on the stack and resolved for ever; found by the blind check.)
/// CR: 608.3e, 614.17d
#[test]
fn a_permanent_spell_that_cant_enter_goes_to_the_graveyard() {
    let src = r#"
      (card "Test Grove" (types land creature) (pt 1 1))
      (card "Test Ban" (cost {0}) (types enchantment) (static (forbid (enters _ land))))
      (card "Test Copier" (cost {0}) (types creature) (pt 0 1)
        (static (replace (enters _ (is this))
          (as-enters (choose c (permanents creature) :by you) (effect :forever (affect this (copy-of c)))))))"#;
    for (ban, left) in [(vec![], vec![]), (vec!["Test Ban"], vec!["Test Copier".to_string()])] {
        let p0 = Spec { hand: vec!["Test Copier"], battlefield: ban, ..Spec::default() };
        let p1 = Spec { battlefield: vec!["Test Grove"], ..Spec::default() };
        let mut d = scenario_with_n(compile(src).unwrap(), vec![p0, p1, Spec::default()], Options::default());
        cast(&mut d, "Test Copier");
        assert_eq!(graveyard(&d), left);
    }
}

// ---------------------------------------------------------------------------------------------
// What the compiler refuses

#[test]
fn malformed_forms_are_refused() {
    let bad = |rule: &str| {
        compile(&format!("(card \"Test Bad\" (cost {{0}}) (types enchantment) (static (affect {rule})))")).is_err()
    };
    assert!(bad("you (skip-step combat-damage)"));
    assert!(bad("you (skip-step)"));
    assert!(bad("this (skip-step draw)"));
    assert!(bad("this (cant-play-lands)"));
    assert!(!bad("you (cant-play-lands)"));
}
