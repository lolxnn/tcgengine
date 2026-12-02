//! Form tests, part 3: event patterns, abilities and the rules of static abilities. Each test
//! derives its expected result from the Comprehensive Rules; a known defect is ignored with its
//! reason.

use tcg_harness::{Driver, P0, P1, P2, Spec};
use tcg_kernel::*;

const P3: PlayerId = PlayerId(3);

fn cards(src: &str) -> Vec<tcg_ir::CardDef> {
    let prelude = tcg_lang::load_prelude(&std::fs::read_to_string("../../cards/prelude.card").unwrap()).unwrap();
    tcg_lang::compile_source(src, &prelude).unwrap()
}

/// An instant costing {0} with this body.
fn instant(name: &str, body: &str) -> String {
    format!("(card \"Test {name}\" (cost {{0}}) (types instant) (spell {body}))\n")
}

fn legal(d: &Driver) -> Vec<Response> {
    let mut out = Vec::new();
    d.game.legal(&mut out);
    out
}

fn settled(g: &Game) -> bool {
    g.stack_len() == 0 && g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Priority))
}

fn named(d: &Driver, name: &str) -> Option<ObjectId> {
    d.game.battlefield().iter().copied().find(|&o| d.game.chars(o).is_some_and(|c| c.name == name))
}

fn perm(d: &Driver, name: &str) -> ObjectId {
    named(d, name).unwrap_or_else(|| panic!("{name} isn't on the battlefield"))
}

fn obj(o: ObjectId) -> TargetChoice {
    TargetChoice::Object(o)
}

fn counters(d: &Driver, name: &str, kind: &str) -> u32 {
    let id = perm(d, name);
    let v = d.game.view(Audience::Omniscient);
    v.battlefield.iter().find(|o| o.id == id).unwrap().counters.iter().filter(|c| c.0 == kind).map(|c| c.1).sum()
}

/// The counters of this kind on each player.
fn player_counters(d: &Driver, kind: &str) -> Vec<u32> {
    let v = d.game.view(Audience::Omniscient);
    v.players.iter().map(|p| p.counters.iter().filter(|c| c.0 == kind).map(|c| c.1).sum()).collect()
}

fn hand(d: &Driver, p: PlayerId) -> usize {
    d.game.view(Audience::Omniscient).players[p.0 as usize].hand.len()
}

fn in_graveyard(d: &Driver, p: PlayerId, name: &str) -> Option<ObjectId> {
    let v = d.game.view(Audience::Omniscient);
    let found = v.players[p.0 as usize]
        .graveyard
        .iter()
        .find(|o| o.card.and_then(|c| d.game.db().get(c)).is_some_and(|c| c.name == name));
    found.map(|o| o.id)
}

/// Pass priority until `p` has it, with nothing resolving meanwhile.
fn give_priority(d: &mut Driver, p: PlayerId) {
    for _ in 0..5 {
        if d.decider() == p {
            return;
        }
        assert!(matches!(d.pending(), DecisionKind::Priority), "{:?}", d.pending());
        d.answer(Response::Pass);
    }
    panic!("P{} never has priority", p.0);
}

/// `p` casts the card from their hand and everything resolves.
fn cast(d: &mut Driver, p: PlayerId, name: &str, targets: &[TargetChoice]) {
    give_priority(d, p);
    d.cast(p, name, targets, vec![]);
    d.pass_until(settled);
}

/// `p` casts the card, and each player passes once: it starts to resolve.
fn cast_and_pass(d: &mut Driver, p: PlayerId, name: &str, targets: &[TargetChoice]) {
    give_priority(d, p);
    d.cast(p, name, targets, vec![]);
    for _ in 0..d.game.players() {
        d.answer(Response::Pass);
    }
}

/// Activate the only ability of `source` (its costs paid with itself) and let everything resolve.
fn activate(d: &mut Driver, p: PlayerId, source: ObjectId, targets: &[TargetChoice]) {
    give_priority(d, p);
    d.activate(source);
    for &t in targets {
        d.answer(Response::Target(t));
    }
    d.pay(vec![Response::Object(source)]);
    d.pass_until(settled);
}

fn done(d: &mut Driver) {
    if matches!(d.pending(), DecisionKind::Declare(_)) && legal(d).contains(&Response::Done) {
        d.answer(Response::Done);
    }
}

fn attack(d: &mut Driver, pairs: &[(ObjectId, PlayerId)]) {
    d.pass_until(|g| g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Declare(DeclareKind::Attackers))));
    for &(attacker, defender) in pairs {
        d.answer(Response::Attack { attacker, defender });
    }
    done(d);
}

fn to_blockers(d: &mut Driver) {
    d.pass_until(|g| g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Declare(DeclareKind::Blockers))));
}

/// On to the first main phase of `p` in turn `turn`.
fn to_main(d: &mut Driver, turn: u32, p: PlayerId) {
    d.pass_until(|g| {
        g.turn_number() == turn && g.active_player() == p && g.step() == Some(Step::PrecombatMain) && settled(g)
    });
}

/// The index of the replacement effect of `source`, the pending choice (616.1).
fn replacement_of(d: &Driver, source: ObjectId) -> Option<u32> {
    let DecisionKind::ChooseNumber { reason: Reason::Replacement { sources }, .. } = d.pending() else {
        return None;
    };
    sources.iter().position(|&s| s == source).map(|i| i as u32)
}

fn two(src: &str, p0: Spec, p1: Spec) -> Driver {
    tcg_harness::scenario_with(cards(src), p0, p1)
}

/// Three or more players who may attack each other.
fn many(src: &str, sides: Vec<Spec>) -> Driver {
    let options = Options { attack: AttackOption::Multiple, ..Options::default() };
    tcg_harness::scenario_with_n(cards(src), sides, options)
}

fn side<'a>(battlefield: Vec<&'a str>, hand: Vec<&'a str>) -> Spec<'a> {
    Spec { battlefield, hand, ..Spec::default() }
}

fn wrath() -> String {
    instant("Wrath", "(destroy (permanents creature))")
}

fn steal() -> String {
    instant("Steal", "(target t (permanents any)) (effect :forever (affect t (control you)))")
}

// ---------------------------------------------------------------------------------------------
// loses-life

/// Losing life: by an effect, by damage, as a payment and by a life total being set lower, each
/// one event with the amount lost. Losing 0 life, gaining life, and damage from a source with
/// infect (poison counters instead) aren't losses.
/// CR: 119.3, 119.4, 119.5, 120.3a, 120.3b
#[test]
fn loses_life_by_every_means() {
    let src = r#"(card "Test Ledger" (cost {0}) (types enchantment)
  (triggered (loses-life you :amount n) (put-counters this charge n) (put-counters this time 1)))
(card "Test Payer" (cost {0}) (types artifact) (activated (cost (pay-life 2)) (gain-life you 4)))
(card "Test Infected" (cost {0}) (types creature) (pt 1 1) (keyword infect)
  (activated (cost) (damage this 3 you)))"#
        .to_string()
        + &instant("Drain", "(lose-life you 3)")
        + &instant("Nothing", "(lose-life you 0)")
        + &instant("Burn", "(damage this 5 you)")
        + &instant("Lower", "(set-life you 4)")
        + &instant("Raise", "(set-life you 20)");
    let mut d = two(
        &src,
        side(
            vec!["Test Ledger", "Test Payer", "Test Infected"],
            vec!["Test Drain", "Test Nothing", "Test Burn", "Test Lower", "Test Raise"],
        ),
        Spec::default(),
    );
    let totals = |d: &Driver| (counters(d, "Test Ledger", "charge"), counters(d, "Test Ledger", "time"));
    cast(&mut d, P0, "Test Drain", &[]);
    assert_eq!(totals(&d), (3, 1), "lose 3");
    cast(&mut d, P0, "Test Nothing", &[]);
    assert_eq!(totals(&d), (3, 1), "losing 0 is no event");
    cast(&mut d, P0, "Test Burn", &[]);
    assert_eq!(totals(&d), (8, 2), "damage is life loss");
    let payer = perm(&d, "Test Payer");
    activate(&mut d, P0, payer, &[]);
    assert_eq!(totals(&d), (10, 3), "paying life is losing it; gaining isn't");
    assert_eq!(d.game.life(P0), 14);
    cast(&mut d, P0, "Test Lower", &[]);
    assert_eq!(totals(&d), (20, 4), "14 set to 4");
    cast(&mut d, P0, "Test Raise", &[]);
    assert_eq!(totals(&d), (20, 4), "set higher: a gain");
    let infected = perm(&d, "Test Infected");
    activate(&mut d, P0, infected, &[]);
    assert_eq!(totals(&d), (20, 4), "poison instead");
    assert_eq!(player_counters(&d, "poison"), vec![3, 0]);
}

/// "Whenever an opponent loses life" with three players: each opponent's loss is its own event,
/// bound to the player who lost, and the controller's own loss isn't one.
/// CR: 119.3, 603.2c
#[test]
fn loses_life_of_each_opponent() {
    let src = r#"(card "Test Leech" (cost {0}) (types enchantment)
  (triggered (loses-life q (opponents) :amount n) (gain-life you n) (draw q 1)))"#
        .to_string()
        + &instant("Pestilence", "(together (for-each p (players) (lose-life p 2)))");
    let mut d = many(&src, vec![side(vec!["Test Leech"], vec!["Test Pestilence"]), Spec::default(), Spec::default()]);
    let before = [hand(&d, P0), hand(&d, P1), hand(&d, P2)];
    cast(&mut d, P0, "Test Pestilence", &[]);
    assert_eq!([d.game.life(P0), d.game.life(P1), d.game.life(P2)], [22, 18, 18]);
    assert_eq!([hand(&d, P0), hand(&d, P1), hand(&d, P2)], [before[0] - 1, before[1] + 1, before[2] + 1]);
}

/// "Whenever an opponent loses life for the first time each turn": the first time for each
/// opponent, as "their second spell each turn" is counted for each player.
/// CR: 603.2
#[test]
fn nth_loss_of_life_counts_each_opponent() {
    let src = r#"(card "Test Leech" (cost {0}) (types enchantment)
  (triggered (loses-life (opponents)) :nth 1 (gain-life you 1)))"#
        .to_string()
        + &instant("Jab", "(target q (players)) (lose-life q 1)");
    let mut d = many(
        &src,
        vec![side(vec!["Test Leech"], vec!["Test Jab", "Test Jab", "Test Jab"]), Spec::default(), Spec::default()],
    );
    cast(&mut d, P0, "Test Jab", &[TargetChoice::Player(P1)]);
    cast(&mut d, P0, "Test Jab", &[TargetChoice::Player(P1)]);
    assert_eq!(d.game.life(P0), 21, "P1's first loss only");
    cast(&mut d, P0, "Test Jab", &[TargetChoice::Player(P2)]);
    assert_eq!(d.game.life(P0), 22, "P2's first loss");
}

/// `:nth 1` of your own events starts again each turn, and counts the events before the source
/// was there: a second gain isn't the first because the source arrived between them.
/// CR: 603.2
#[test]
fn nth_counts_the_turn_not_the_source() {
    let src = r#"(card "Test Diary" (cost {0}) (types artifact)
  (triggered (gains-life you) :nth 1 (put-counters this charge 1)))
(card "Test Flask" (cost {0}) (types artifact) (activated (cost) (gain-life you 1)))"#;
    let mut d = two(src, side(vec!["Test Flask"], vec!["Test Diary"]), Spec::default());
    let flask = perm(&d, "Test Flask");
    activate(&mut d, P0, flask, &[]);
    cast(&mut d, P0, "Test Diary", &[]);
    activate(&mut d, P0, flask, &[]);
    assert_eq!(counters(&d, "Test Diary", "charge"), 0, "the second gain of the turn");
    to_main(&mut d, 2, P1);
    activate(&mut d, P0, flask, &[]);
    assert_eq!(counters(&d, "Test Diary", "charge"), 1, "the first of the next turn");
    activate(&mut d, P0, flask, &[]);
    assert_eq!(counters(&d, "Test Diary", "charge"), 1);
}

/// "Whenever one or more creatures die for the second time each turn": creatures dying together
/// are one time.
/// CR: 603.2c
#[test]
fn nth_under_one_or_more_counts_batches() {
    let src = r#"(card "Test Diary" (cost {0}) (types artifact)
  (triggered (one-or-more (dies _ any)) :nth 2 (gain-life you 1)))"#
        .to_string()
        + &wrath();
    let mut d =
        two(&src, side(vec!["Test Diary", "Runeclaw Bear", "Elite Vanguard"], vec!["Test Wrath"]), Spec::default());
    cast(&mut d, P0, "Test Wrath", &[]);
    assert_eq!(d.game.life(P0), 20, "two creatures at once are the first time");
}

// ---------------------------------------------------------------------------------------------
// counters-removed

/// The amount is what was removed, not what was asked for; other kinds don't match; nothing
/// removed is no event; `:last` only when none of that kind is left.
/// CR: 122.1, 603.2
#[test]
fn counters_removed_amount_kind_and_last() {
    let src = r#"(card "Test Vessel" (cost {0}) (types artifact))
(card "Test Ledger" (cost {0}) (types enchantment)
  (triggered (counters-removed _ artifact :kind charge :amount n) (gain-life you n))
  (triggered (counters-removed _ artifact :kind charge :last) (draw you 1))
  (triggered (counters-removed _ (is this)) (gain-life you 100)))"#
        .to_string()
        + &instant("Fill", "(for-each x (permanents artifact) (put-counters x charge 5) (put-counters x time 1))")
        + &instant("Sap", "(remove-counters (permanents artifact) charge 2)")
        + &instant("Age", "(remove-counters (permanents artifact) time 1)");
    let mut d = two(
        &src,
        side(
            vec!["Test Vessel", "Test Ledger"],
            vec!["Test Fill", "Test Age", "Test Sap", "Test Sap", "Test Sap", "Test Sap"],
        ),
        Spec::default(),
    );
    cast(&mut d, P0, "Test Fill", &[]);
    cast(&mut d, P0, "Test Age", &[]);
    assert_eq!(d.game.life(P0), 20, "another kind");
    let mut seen = Vec::new();
    for _ in 0..4 {
        let before = hand(&d, P0) - 1;
        cast(&mut d, P0, "Test Sap", &[]);
        seen.push((d.game.life(P0), hand(&d, P0) - before));
    }
    assert_eq!(seen, vec![(22, 0), (24, 0), (25, 1), (25, 0)]);
}

/// The state-based action that removes +1/+1 and -1/-1 counters in pairs removes counters.
/// CR: 704.5q, 122.3
#[test]
fn counters_removed_in_pairs() {
    let src = r#"(card "Test Bearer" (cost {0}) (types creature) (pt 9 9))
(card "Test Ledger" (cost {0}) (types enchantment)
  (triggered (counters-removed _ any :kind +1/+1 :amount n) (gain-life you n))
  (triggered (counters-removed _ any :kind +1/+1 :last) (gain-life you 100))
  (triggered (counters-removed _ any :kind -1/-1 :last) (gain-life you 10)))"#
        .to_string()
        + &instant("Grow", "(put-counters (permanents creature) +1/+1 3)")
        + &instant("Shrink", "(put-counters (permanents creature) -1/-1 2)");
    let mut d = two(&src, side(vec!["Test Bearer", "Test Ledger"], vec!["Test Grow", "Test Shrink"]), Spec::default());
    cast(&mut d, P0, "Test Grow", &[]);
    cast(&mut d, P0, "Test Shrink", &[]);
    assert_eq!(counters(&d, "Test Bearer", "+1/+1"), 1);
    assert_eq!(d.game.life(P0), 32, "two of each removed; the last -1/-1, not the last +1/+1");
}

/// Damage to a planeswalker removes loyalty counters: no more than it has.
/// CR: 120.3c, 122.1
#[test]
fn counters_removed_from_a_planeswalker_by_damage() {
    let src = r#"(card "Test Walker" (cost {0}) (types planeswalker) (loyalty 3)
  (loyalty-ability +1 (draw you 1)))
(card "Test Ledger" (cost {0}) (types enchantment)
  (triggered (counters-removed _ planeswalker :kind loyalty :amount n) (gain-life you n)))"#
        .to_string()
        + &instant("Sting", "(target t any-target) (damage this 2 t)")
        + &instant("Bolt", "(target t any-target) (damage this 5 t)");
    let mut d = two(&src, side(vec!["Test Ledger"], vec!["Test Walker", "Test Sting", "Test Bolt"]), Spec::default());
    cast(&mut d, P0, "Test Walker", &[]);
    let w = perm(&d, "Test Walker");
    cast(&mut d, P0, "Test Sting", &[obj(w)]);
    assert_eq!(d.game.life(P0), 22);
    cast(&mut d, P0, "Test Bolt", &[obj(w)]);
    assert!(named(&d, "Test Walker").is_none());
    assert_eq!(d.game.life(P0), 23, "it had one loyalty counter left");
}

// ---------------------------------------------------------------------------------------------
// not-blocked, attacks, blocks

/// "Attacks and isn't blocked", with two players attacked: only the creatures no blocker was
/// declared for; a creature whose blocker is then removed stays blocked; one put onto the
/// battlefield attacking counts though it never "attacked".
/// CR: 509.1h, 509.3g, 508.3a
#[test]
fn not_blocked_in_a_three_player_combat() {
    let src = r#"(card "Test Scout" (cost {0}) (types creature) (pt 1 1))
(card "Test Rider" (cost {0}) (types creature) (pt 1 1)
  (triggered (attacks _ (is this))
    (create-tokens 1 (token "Test Squire" (types creature) (subtypes soldier) (pt 1 1)) :attacking)))
(card "Test Herald" (cost {0}) (types enchantment)
  (triggered (not-blocked _ (controlled-by you)) (put-counters this charge 1))
  (triggered (attacks _ (controlled-by you)) (put-counters this time 1)))
(card "Test Wall" (cost {0}) (types creature) (pt 0 5))"#
        .to_string()
        + &instant("Doom", "(target t (permanents creature)) (destroy t)");
    let mut d = many(
        &src,
        vec![
            side(vec!["Test Scout", "Test Rider", "Runeclaw Bear", "Test Herald"], vec!["Test Doom"]),
            side(vec!["Test Wall"], vec![]),
            Spec::default(),
        ],
    );
    let (scout, rider, bear) = (perm(&d, "Test Scout"), perm(&d, "Test Rider"), perm(&d, "Runeclaw Bear"));
    attack(&mut d, &[(scout, P1), (rider, P2), (bear, P1)]);
    for _ in 0..60 {
        match d.pending() {
            DecisionKind::Declare(DeclareKind::Blockers) => break,
            DecisionKind::Priority => d.answer(Response::Pass),
            _ => {
                let r = legal(&d)[0].clone();
                d.answer(r);
            }
        }
    }
    assert_eq!(counters(&d, "Test Herald", "time"), 3, "three declared attackers, not the token");
    let wall = perm(&d, "Test Wall");
    assert_eq!(d.decider(), P1);
    d.answer(Response::Block { blocker: wall, attacker: scout });
    while matches!(d.pending(), DecisionKind::Declare(_)) {
        done(&mut d);
    }
    d.pass_until(settled);
    assert_eq!(d.game.step(), Some(Step::DeclareBlockers));
    assert_eq!(counters(&d, "Test Herald", "charge"), 3, "the rider, the bear and the token");
    cast(&mut d, P0, "Test Doom", &[obj(wall)]);
    assert_eq!(counters(&d, "Test Herald", "charge"), 3, "a blocked creature stays blocked");
    d.pass_until(|g| g.step() == Some(Step::PostcombatMain));
    assert_eq!(counters(&d, "Test Herald", "charge"), 3);
    assert_eq!(d.game.life(P1) + d.game.life(P2), 40 - 4, "the scout deals no damage");
}

/// A `not-blocked` trigger of the defending player, reading the attacker's controller.
/// CR: 509.1h, 509.3g
#[test]
fn not_blocked_of_another_players_creature() {
    let src = r#"(card "Test Toll" (cost {0}) (types enchantment)
  (triggered (not-blocked x (not (controlled-by you))) (lose-life (controller-of x) 1)))"#;
    let mut d = two(src, side(vec!["Runeclaw Bear", "Elite Vanguard"], vec![]), side(vec!["Test Toll"], vec![]));
    let (a, b) = (perm(&d, "Runeclaw Bear"), perm(&d, "Elite Vanguard"));
    attack(&mut d, &[(a, P1), (b, P1)]);
    d.pass_until(|g| g.step() == Some(Step::PostcombatMain));
    assert_eq!(d.game.life(P0), 18);
}

/// "Whenever one or more creatures attack a player" triggers once for each player attacked,
/// with `:count` the creatures attacking that player; `:alone` sees one attacker only.
/// CR: 508.3b, 506.5
#[test]
fn one_or_more_attack_each_player_counted() {
    let src = r#"(card "Test Horn" (cost {0}) (types enchantment)
  (triggered (one-or-more (attacks _ (controlled-by you) :defender (p (opponents))) :count n)
    (lose-life p n) (put-counters this charge 1))
  (triggered (attacks _ any :alone) (put-counters this time 1)))"#;
    let mut d = many(
        src,
        vec![
            side(vec!["Test Horn", "Runeclaw Bear", "Elite Vanguard", "Grizzly Bears"], vec![]),
            Spec::default(),
            Spec::default(),
        ],
    );
    let (a, b, c) = (perm(&d, "Runeclaw Bear"), perm(&d, "Elite Vanguard"), perm(&d, "Grizzly Bears"));
    attack(&mut d, &[(a, P1), (b, P1), (c, P2)]);
    d.pass_until(settled);
    assert_eq!((d.game.life(P1), d.game.life(P2)), (18, 19));
    assert_eq!((counters(&d, "Test Horn", "charge"), counters(&d, "Test Horn", "time")), (2, 0));
}

/// `blocks` once for a creature blocking two; `blocks :attacker` and `blocked-by` once for each
/// pair; `becomes-blocked` once for each attacker.
/// CR: 509.3a, 509.3b, 509.3c, 509.3d
#[test]
fn block_patterns_with_a_double_blocker() {
    let src = r#"(card "Test Giant" (cost {0}) (types creature) (pt 0 9) (static (affect this (block-additional 1))))
(card "Test Scribe" (cost {0}) (types enchantment)
  (triggered (blocks _ any) (put-counters this charge 1))
  (triggered (blocks _ any :attacker (_ (power >= 2))) (put-counters this time 1))
  (triggered (blocked-by _ any :blocker (_ any)) (put-counters this age 1))
  (triggered (becomes-blocked _ any) (put-counters this lore 1)))
(card "Test Imp" (cost {0}) (types creature) (pt 1 1))"#;
    let mut d = two(
        src,
        side(vec!["Runeclaw Bear", "Test Imp", "Test Scribe"], vec![]),
        side(vec!["Test Giant", "Elite Vanguard"], vec![]),
    );
    let (bear, imp) = (perm(&d, "Runeclaw Bear"), perm(&d, "Test Imp"));
    let (giant, vanguard) = (perm(&d, "Test Giant"), perm(&d, "Elite Vanguard"));
    attack(&mut d, &[(bear, P1), (imp, P1)]);
    to_blockers(&mut d);
    for (blocker, attacker) in [(giant, bear), (giant, imp), (vanguard, bear)] {
        d.answer(Response::Block { blocker, attacker });
    }
    done(&mut d);
    d.pass_until(settled);
    let c = |k| counters(&d, "Test Scribe", k);
    assert_eq!((c("charge"), c("time"), c("age"), c("lore")), (2, 2, 3, 2));
}

// ---------------------------------------------------------------------------------------------
// Control

/// "When you lose control of this": it looks back, so the player who lost it is the ability's
/// controller, though the permanent is another player's afterwards.
/// CR: 603.10d
#[test]
fn losing_control_of_the_source_itself() {
    let src = r#"(card "Test Heirloom" (cost {0}) (types artifact)
  (triggered (loses-control _ (is this) :by you) (gain-life you 5)))"#
        .to_string()
        + &steal();
    let mut d = two(&src, side(vec!["Test Heirloom"], vec![]), side(vec![], vec!["Test Steal"]));
    let h = perm(&d, "Test Heirloom");
    cast(&mut d, P1, "Test Steal", &[obj(h)]);
    assert_eq!(d.game.chars(h).unwrap().controller, P1);
    assert_eq!((d.game.life(P0), d.game.life(P1)), (25, 20), "P0 lost control of it");
}

/// Losing control of another permanent, and gaining control, with three players: only the player
/// it left and the player it came to; an effect that changes nothing is no event; the end of the
/// effect is a change back.
/// CR: 603.2, 603.10d
#[test]
fn gaining_and_losing_control() {
    let src = r#"(card "Test Notary" (cost {0}) (types enchantment)
  (triggered (loses-control _ creature :by you) (gain-life you 1))
  (triggered (gains-control _ (and creature (controlled-by you))) (gain-life you 10)))"#
        .to_string()
        + &instant("Borrow", "(target t (permanents any)) (effect :end-of-turn (affect t (control you)))");
    let n = || side(vec!["Test Notary"], vec!["Test Borrow"]);
    let mut d = many(&src, vec![side(vec!["Test Notary", "Runeclaw Bear"], vec!["Test Borrow"]), n(), n()]);
    let bear = perm(&d, "Runeclaw Bear");
    let lives = |d: &Driver| [d.game.life(P0), d.game.life(P1), d.game.life(P2)];
    cast(&mut d, P0, "Test Borrow", &[obj(bear)]);
    assert_eq!(lives(&d), [20, 20, 20], "P0 already controls it");
    cast(&mut d, P1, "Test Borrow", &[obj(bear)]);
    assert_eq!(lives(&d), [21, 30, 20]);
    cast(&mut d, P2, "Test Borrow", &[obj(bear)]);
    assert_eq!(lives(&d), [21, 31, 30]);
    d.pass_until(|g| g.turn_number() == 2 && g.step() == Some(Step::PrecombatMain));
    assert_eq!(d.game.chars(bear).unwrap().controller, P0);
    assert_eq!(lives(&d), [31, 31, 31], "back to P0 as the effects end together");
}

/// A trigger is controlled by the player who controlled its source as it triggered: the source
/// stolen in response, "you" is still that player.
/// CR: 603.3a, 113.8
#[test]
fn source_stolen_in_response_keeps_the_controller() {
    let src = r#"(card "Test Idol" (cost {0}) (types artifact)
  (triggered (gains-life you) (draw you 1)))"#
        .to_string()
        + &instant("Sip", "(gain-life you 1)")
        + &steal();
    let mut d = two(&src, side(vec!["Test Idol"], vec!["Test Sip"]), side(vec![], vec!["Test Steal"]));
    let idol = perm(&d, "Test Idol");
    let before = (hand(&d, P0), hand(&d, P1));
    cast_and_pass(&mut d, P0, "Test Sip", &[]);
    assert_eq!(d.game.stack_len(), 1, "the trigger");
    cast(&mut d, P1, "Test Steal", &[obj(idol)]);
    assert_eq!(d.game.chars(idol).unwrap().controller, P1);
    assert_eq!((hand(&d, P0), hand(&d, P1)), (before.0, before.1 - 1), "P0 draws");
}

// ---------------------------------------------------------------------------------------------
// Looking back

/// Abilities that trigger when a card leaves a graveyard look back: the source exiled together
/// with the cards sees them leave.
/// CR: 603.10a
#[test]
fn leaving_a_graveyard_looks_back_for_the_source() {
    let src = r#"(card "Test Crypt" (cost {0}) (types artifact)
  (triggered (moves _ (owned-by you) :from graveyard) (gain-life you 1)))"#
        .to_string()
        + &instant("Cleanse", "(exile (union (permanents artifact) (objects graveyard creature)))");
    let mut d = two(
        &src,
        Spec {
            battlefield: vec!["Test Crypt"],
            hand: vec!["Test Cleanse"],
            graveyard: vec!["Runeclaw Bear", "Elite Vanguard"],
            ..Spec::default()
        },
        Spec::default(),
    );
    cast(&mut d, P0, "Test Cleanse", &[]);
    assert!(named(&d, "Test Crypt").is_none() && in_graveyard(&d, P0, "Runeclaw Bear").is_none());
    assert_eq!(d.game.life(P0), 22, "both cards left while it was on the battlefield");
}

/// The other side of looking back: a permanent that returns from the graveyard wasn't on the
/// battlefield just before, so its own ability doesn't see the cards leaving with it.
/// CR: 603.10a
#[test]
fn leaving_a_graveyard_ignores_a_source_arriving_with_it() {
    let src = r#"(card "Test Crypt" (cost {0}) (types artifact)
  (triggered (moves _ (owned-by you) :from graveyard) (gain-life you 1)))"#
        .to_string()
        + &instant("Return", "(move (objects graveyard (or artifact creature)) :to battlefield)");
    let mut d = two(
        &src,
        Spec { hand: vec!["Test Return"], graveyard: vec!["Test Crypt", "Runeclaw Bear"], ..Spec::default() },
        Spec::default(),
    );
    cast(&mut d, P0, "Test Return", &[]);
    assert!(named(&d, "Test Crypt").is_some() && named(&d, "Runeclaw Bear").is_some());
    assert_eq!(d.game.life(P0), 20);
}

/// "Whenever a creature card leaves your graveyard" looks at the card as it was in the graveyard:
/// a card that isn't a creature as it enters was a creature card.
/// CR: 603.10a, 603.10
#[test]
fn a_card_leaving_a_graveyard_is_read_as_it_was_there() {
    let src = r#"(card "Test God" (cost {0}) (types enchantment creature) (pt 5 5)
  (static (affect this (remove-types creature))))
(card "Test Crypt" (cost {0}) (types artifact)
  (triggered (moves _ (and creature (owned-by you)) :from graveyard) (gain-life you 1)))"#
        .to_string()
        + &instant("Return", "(move (objects graveyard enchantment) :to battlefield)");
    let mut d = two(
        &src,
        Spec {
            battlefield: vec!["Test Crypt"],
            hand: vec!["Test Return"],
            graveyard: vec!["Test God"],
            ..Spec::default()
        },
        Spec::default(),
    );
    cast(&mut d, P0, "Test Return", &[]);
    let god = perm(&d, "Test God");
    assert!(!d.game.chars(god).unwrap().is(tcg_ir::CardType::Creature));
    assert_eq!(d.game.life(P0), 21);
}

/// Creatures of three players die at once, one of them stolen, one ability granted by a permanent
/// dying with its creature and one silenced by a creature dying with it: the abilities and the
/// controllers just before count.
/// CR: 603.10a, 603.10
#[test]
fn dies_uses_the_abilities_and_controllers_before() {
    let src = r#"(card "Test Anthem" (cost {0}) (types creature) (pt 1 1)
  (static (affect (permanents (and creature other (controlled-by you)))
    (add-ability (triggered (dies _ (is this)) (gain-life you 10))))))
(card "Test Mute" (cost {0}) (types creature) (pt 1 1)
  (static (affect (permanents (name "Test Loud")) (lose-all-abilities))))
(card "Test Loud" (cost {0}) (types creature) (pt 1 1) (triggered (dies _ (is this)) (gain-life you 100)))
(card "Test Mourner" (cost {0}) (types enchantment)
  (triggered (dies _ (controlled-by you)) (gain-life you 1)))"#
        .to_string()
        + &wrath()
        + &steal();
    let mut d = many(
        &src,
        vec![
            side(vec!["Test Mourner"], vec!["Test Wrath", "Test Steal"]),
            side(vec!["Test Anthem", "Runeclaw Bear", "Test Mourner"], vec![]),
            side(vec!["Test Mute", "Test Loud"], vec![]),
        ],
    );
    let loud = perm(&d, "Test Loud");
    cast(&mut d, P0, "Test Steal", &[obj(loud)]);
    cast(&mut d, P0, "Test Wrath", &[]);
    assert_eq!(
        [d.game.life(P0), d.game.life(P1), d.game.life(P2)],
        [21, 32, 20],
        "P0's stolen creature (silent), P1's two with one granted ability"
    );
}

/// An ability in a graveyard sees only what dies after the card got there, not what died in the
/// same event; it is the owner's, though another player controlled the creature.
/// CR: 603.10a, 113.6
#[test]
fn graveyard_trigger_of_a_card_dying_in_the_same_event() {
    let src = r#"(card "Test Ghost" (cost {0}) (types creature) (pt 1 1)
  (triggered (dies _ any) :zone graveyard (gain-life you 1)))"#
        .to_string()
        + &steal()
        + &instant("Token", "(create-tokens 1 (token \"Test Goblin\" (types creature) (pt 1 1)))")
        + &wrath();
    let mut d = two(
        &src,
        side(vec!["Test Ghost", "Runeclaw Bear"], vec!["Test Wrath", "Test Token", "Test Wrath"]),
        side(vec![], vec!["Test Steal"]),
    );
    let ghost = perm(&d, "Test Ghost");
    cast(&mut d, P1, "Test Steal", &[obj(ghost)]);
    cast(&mut d, P0, "Test Wrath", &[]);
    assert!(in_graveyard(&d, P0, "Test Ghost").is_some());
    assert_eq!((d.game.life(P0), d.game.life(P1)), (20, 20), "they died together");
    cast(&mut d, P0, "Test Token", &[]);
    cast(&mut d, P0, "Test Wrath", &[]);
    assert_eq!((d.game.life(P0), d.game.life(P1)), (21, 20), "a token later");
}

/// "Becomes unattached from a creature" when the creature dies: it looks back at the creature.
/// CR: 603.10c, 701.3d
#[test]
fn unattached_from_a_creature_that_died() {
    let src = r#"(card "Test Blade" (cost {0}) (types artifact) (subtypes equipment)
  (triggered (unattached _ (is this) :host (_ creature)) (gain-life you 1)))"#
        .to_string()
        + &instant("Equip", "(target e (permanents artifact)) (target t (permanents creature)) (attach e t)")
        + &wrath();
    let mut d = two(&src, side(vec!["Test Blade", "Runeclaw Bear"], vec!["Test Equip", "Test Wrath"]), Spec::default());
    let on = [obj(perm(&d, "Test Blade")), obj(perm(&d, "Runeclaw Bear"))];
    cast(&mut d, P0, "Test Equip", &on);
    cast(&mut d, P0, "Test Wrath", &[]);
    assert!(named(&d, "Test Blade").is_some());
    assert_eq!(d.game.life(P0), 21);
}

/// "Becomes unattached from a Goblin", the Equipment itself making its creature a Goblin: the
/// creature is read as it was just before. Moved to another creature, it becomes unattached too.
/// CR: 603.10c, 701.3d
#[test]
fn unattached_reads_the_host_before() {
    let src = r#"(card "Test Mask" (cost {0}) (types artifact) (subtypes equipment)
  (static (affect (enchanted) (add-subtypes goblin)))
  (triggered (unattached _ (is this) :host (_ (subtype goblin))) (gain-life you 1)))"#
        .to_string()
        + &instant("Equip", "(target e (permanents artifact)) (target t (permanents creature)) (attach e t)")
        + &instant("Drop", "(unattach (permanents artifact))");
    let mut d = two(
        &src,
        side(vec!["Test Mask", "Runeclaw Bear", "Elite Vanguard"], vec!["Test Equip", "Test Equip", "Test Drop"]),
        Spec::default(),
    );
    let (a, b) = (perm(&d, "Runeclaw Bear"), perm(&d, "Elite Vanguard"));
    let mask = obj(perm(&d, "Test Mask"));
    cast(&mut d, P0, "Test Equip", &[mask, obj(a)]);
    assert!(d.game.chars(a).unwrap().subtypes.iter().any(|s| s == "goblin"));
    cast(&mut d, P0, "Test Equip", &[mask, obj(b)]);
    assert_eq!(d.game.life(P0), 21, "moved away from a Goblin");
    cast(&mut d, P0, "Test Drop", &[]);
    assert_eq!(d.game.life(P0), 22, "unattached from a Goblin");
}

/// An Equipment and its creature leave together: it becomes unattached once.
/// CR: 701.3d, 603.10a
#[test]
fn unattached_as_both_leave() {
    let src = r#"(card "Test Blade" (cost {0}) (types artifact) (subtypes equipment)
  (triggered (unattached _ (is this) :host (_ creature)) (gain-life you 1)))"#
        .to_string()
        + &instant("Equip", "(target e (permanents artifact)) (target t (permanents creature)) (attach e t)")
        + &instant("Flood", "(move (permanents (or artifact creature)) :to hand)");
    let mut d = two(&src, side(vec!["Test Blade", "Runeclaw Bear"], vec!["Test Equip", "Test Flood"]), Spec::default());
    let on = [obj(perm(&d, "Test Blade")), obj(perm(&d, "Runeclaw Bear"))];
    cast(&mut d, P0, "Test Equip", &on);
    cast(&mut d, P0, "Test Flood", &[]);
    assert!(named(&d, "Test Blade").is_none());
    assert_eq!(d.game.life(P0), 21);
}

/// "Whenever a player loses the game": two opponents lose at once, an ability triggers for each
/// (the pattern names no players).
/// CR: 104.3b, 603.2c
#[test]
fn loses_game_triggers_without_players() {
    let src = r#"(card "Test Throne" (cost {0}) (types enchantment)
  (triggered (loses-game) (gain-life you 5)))"#
        .to_string()
        + &instant(
            "Doom",
            "(target q (players)) (target r (players) :other-than q) (together (lose-life q 50) (lose-life r 50))",
        );
    let mut d = many(
        &src,
        vec![side(vec!["Test Throne"], vec!["Test Doom"]), Spec::default(), Spec::default(), Spec::default()],
    );
    cast(&mut d, P0, "Test Doom", &[TargetChoice::Player(P1), TargetChoice::Player(P2)]);
    assert_eq!(d.game.life(P0), 30);
    assert_eq!(d.game.life(P3), 20);
}

/// "Whenever a player loses the game": two opponents lose at once, an ability triggers for each.
/// "An opponent loses" reads the players just before.
/// CR: 104.3b, 603.2c, 603.10f
#[test]
fn loses_game_triggers_for_each_player() {
    let src = r#"(card "Test Throne" (cost {0}) (types enchantment)
  (triggered (loses-game (opponents)) (gain-life you 5)))"#
        .to_string()
        + &instant(
            "Doom",
            "(target q (players)) (target r (players) :other-than q) (together (lose-life q 50) (lose-life r 50))",
        );
    let mut d = many(
        &src,
        vec![side(vec!["Test Throne"], vec!["Test Doom"]), Spec::default(), Spec::default(), Spec::default()],
    );
    cast(&mut d, P0, "Test Doom", &[TargetChoice::Player(P1), TargetChoice::Player(P2)]);
    assert_eq!(d.game.life(P0), 30);
    assert_eq!(d.game.life(P3), 20);
}

/// A player who concedes loses the game.
/// CR: 104.3a, 603.2
#[test]
fn loses_game_triggers_for_a_concession() {
    let src = r#"(card "Test Throne" (cost {0}) (types enchantment)
  (triggered (loses-game) (gain-life you 5)))"#;
    let mut d = many(src, vec![side(vec!["Test Throne"], vec![]), Spec::default(), Spec::default()]);
    d.game.concede(P1).unwrap();
    d.answer(Response::Pass);
    d.pass_until(settled);
    assert_eq!(d.game.life(P0), 25);
}

/// The permanent with the ability is owned by the player who loses and leaves with them: the
/// ability looks back, and its controller is still in the game.
/// CR: 603.10f, 800.4a
#[test]
fn loses_game_trigger_of_a_borrowed_permanent() {
    let src = r#"(card "Test Throne" (cost {0}) (types enchantment)
  (triggered (loses-game) (gain-life you 5)))"#
        .to_string()
        + &steal()
        + &instant("Doom", "(target q (players)) (lose-life q 50)");
    let mut d = many(
        &src,
        vec![side(vec![], vec!["Test Steal", "Test Doom"]), side(vec!["Test Throne"], vec![]), Spec::default()],
    );
    let t = perm(&d, "Test Throne");
    cast(&mut d, P0, "Test Steal", &[obj(t)]);
    cast(&mut d, P0, "Test Doom", &[TargetChoice::Player(P1)]);
    assert!(named(&d, "Test Throne").is_none(), "it left with its owner");
    assert_eq!(d.game.life(P0), 25);
}

// ---------------------------------------------------------------------------------------------
// Sources that left

const BOMB: &str = r#"(card "Test Bomb" (cost {0}) (types creature) (colors red) (pt 1 1)
  (activated (cost (sacrifice _ (permanents (is this)))) (target t any-target) (damage this 2 t)))
"#;

/// "Whenever a creature you control deals damage": a creature sacrificed for its own ability's
/// cost is the source, by its last known information.
/// CR: 608.2h, 113.7a, 120.7
#[test]
fn damage_source_that_left_matches_a_trigger() {
    let src = BOMB.to_string()
        + r#"(card "Test Watcher" (cost {0}) (types enchantment)
  (triggered (dealt-damage :source (_ (and creature (controlled-by you))) :to-player (_ (opponents))) (gain-life you 1)))"#;
    let mut d = two(&src, side(vec!["Test Bomb", "Test Watcher"], vec![]), Spec::default());
    let b = perm(&d, "Test Bomb");
    activate(&mut d, P0, b, &[TargetChoice::Player(P1)]);
    assert_eq!((d.game.life(P0), d.game.life(P1)), (21, 18));
}

/// The same source under a replacement of damage from red sources.
/// CR: 608.2h, 113.7a, 614.1
#[test]
fn damage_source_that_left_matches_a_replacement() {
    let src = BOMB.to_string()
        + r#"(card "Test Furnace" (cost {0}) (types enchantment)
  (static (replace (dealt-damage :source (_ (color red)) :amount n) (modify (amount (* 2 n))))))"#;
    let mut d = two(&src, side(vec!["Test Bomb", "Test Furnace"], vec![]), Spec::default());
    let b = perm(&d, "Test Bomb");
    activate(&mut d, P0, b, &[TargetChoice::Player(P1)]);
    assert_eq!(d.game.life(P1), 16);
}

/// The same source under a prevention of damage from red sources.
/// CR: 608.2h, 113.7a, 615.1
#[test]
fn damage_source_that_left_matches_a_prevention() {
    let src = BOMB.to_string()
        + r#"(card "Test Ward" (cost {0}) (types enchantment)
  (static (prevent (dealt-damage :source (_ (color red)) :to-player (_ you)))))"#;
    let mut d = two(&src, side(vec!["Test Bomb"], vec![]), side(vec!["Test Ward"], vec![]));
    let b = perm(&d, "Test Bomb");
    activate(&mut d, P0, b, &[TargetChoice::Player(P1)]);
    assert_eq!(d.game.life(P1), 20);
}

/// "Becomes the target of a spell or ability an opponent controls": an ability whose source was
/// sacrificed to pay for it; an ability you control doesn't count.
/// CR: 115.1, 113.7a
#[test]
fn becomes_target_of_an_ability_whose_source_left() {
    let src = BOMB.to_string()
        + r#"(card "Test Shy" (cost {0}) (types creature) (pt 2 9)
  (triggered (becomes-target _ (is this) :by (_ (controlled-by (opponents)))) (gain-life you 1)))"#;
    let mut d =
        many(&src, vec![side(vec!["Test Shy", "Test Bomb"], vec![]), side(vec!["Test Bomb"], vec![]), Spec::default()]);
    let shy = perm(&d, "Test Shy");
    for (p, life) in [(P0, 20), (P1, 21)] {
        let b = d
            .game
            .battlefield()
            .iter()
            .copied()
            .find(|&o| d.game.chars(o).is_some_and(|c| c.name == "Test Bomb" && c.controller == p))
            .unwrap();
        activate(&mut d, p, b, &[obj(shy)]);
        assert_eq!(d.game.life(P0), life, "P{}'s", p.0);
    }
}

// ---------------------------------------------------------------------------------------------
// destroyed, sacrificed, discarded

/// "Whenever a creature is destroyed": a destruction that can't be regenerated is a destruction
/// (701.19c only keeps regeneration from applying).
/// CR: 701.8a, 701.8b, 701.19c
#[test]
fn destroyed_without_regeneration_triggers() {
    let src = r#"(card "Test Witness" (cost {0}) (types enchantment)
  (triggered (destroyed _ creature) (gain-life you 1)))"#
        .to_string()
        + &instant("Terror", "(target t (permanents creature)) (destroy t :no-regenerate)");
    let mut d = two(&src, side(vec!["Test Witness", "Runeclaw Bear"], vec!["Test Terror"]), Spec::default());
    let b = perm(&d, "Runeclaw Bear");
    cast(&mut d, P0, "Test Terror", &[obj(b)]);
    assert!(named(&d, "Runeclaw Bear").is_none());
    assert_eq!(d.game.life(P0), 21);
}

/// Destroyed: by an effect, by lethal damage and by deathtouch; not sacrificed, not for 0
/// toughness, not indestructible. An ability sees its own source's destruction.
/// CR: 701.8b, 704.5f, 704.5g, 704.5h, 702.12b, 603.10a
#[test]
fn destroyed_by_what() {
    let src = r#"(card "Test Witness" (cost {0}) (types enchantment)
  (triggered (destroyed _ any) (gain-life you 1)))
(card "Test Viper" (cost {0}) (types creature) (pt 0 3) (keyword deathtouch)
  (activated (cost) (target t (permanents creature)) (damage this 1 t)))
(card "Test Giant" (cost {0}) (types creature) (pt 5 5))
(card "Test Statue" (cost {0}) (types artifact) (keyword indestructible))"#
        .to_string()
        + &instant("Bolt", "(target t (permanents creature)) (damage this 2 t)")
        + &instant("Shrink", "(target t (permanents creature)) (effect :end-of-turn (affect t (modify-pt 0 -9)))")
        + &instant("Doom", "(target t (permanents any)) (destroy t)")
        + &instant("Edict", "(sacrifice (permanents (and creature (controlled-by you))))");
    let mut d = two(
        &src,
        side(
            vec!["Test Witness", "Test Viper", "Runeclaw Bear", "Test Giant", "Elite Vanguard", "Test Statue"],
            vec!["Test Bolt", "Test Shrink", "Test Doom", "Test Doom", "Test Edict"],
        ),
        Spec::default(),
    );
    let t = |d: &Driver, n: &str| [obj(perm(d, n))];
    let x = t(&d, "Runeclaw Bear");
    cast(&mut d, P0, "Test Bolt", &x);
    assert_eq!(d.game.life(P0), 21, "lethal damage");
    let (v, x) = (perm(&d, "Test Viper"), t(&d, "Test Giant"));
    activate(&mut d, P0, v, &x);
    assert_eq!(d.game.life(P0), 22, "deathtouch");
    let x = t(&d, "Elite Vanguard");
    cast(&mut d, P0, "Test Shrink", &x);
    assert!(named(&d, "Elite Vanguard").is_none());
    assert_eq!(d.game.life(P0), 22, "0 toughness");
    let x = t(&d, "Test Statue");
    cast(&mut d, P0, "Test Doom", &x);
    assert_eq!(d.game.life(P0), 22, "indestructible");
    cast(&mut d, P0, "Test Edict", &[]);
    assert!(named(&d, "Test Viper").is_none());
    assert_eq!(d.game.life(P0), 22, "sacrificed");
    let x = t(&d, "Test Witness");
    cast(&mut d, P0, "Test Doom", &x);
    assert_eq!(d.game.life(P0), 23, "it sees its own destruction");
}

/// A sacrifice, a discard and a death with "would be put into a graveyard, exile it instead": a
/// sacrifice and a discard still happened, nothing died, tokens included.
/// CR: 614.6, 700.4, 701.9a, 701.21a
#[test]
fn exiled_instead_is_sacrificed_and_discarded_but_not_dead() {
    let src = r#"(card "Test Peace" (cost {0}) (types enchantment)
  (static (replace (moves _ any :to graveyard) (modify (to exile)))))
(card "Test Ledger" (cost {0}) (types artifact)
  (triggered (dies _ any) (put-counters this time 1))
  (triggered (sacrificed _ (controlled-by you)) (put-counters this charge 1))
  (triggered (discarded _ (owned-by you)) (put-counters this age 1)))"#
        .to_string()
        + &instant("Tokens", "(create-tokens 2 (token \"Test Goblin\" (types creature) (pt 1 1)))")
        + &instant("Edict", "(sacrifice (permanents (and creature (controlled-by you))))")
        + &instant("Loot", "(discard (cards-in you hand creature))");
    let mut d = two(
        &src,
        side(
            vec!["Test Peace", "Test Ledger", "Elite Vanguard"],
            vec!["Test Tokens", "Test Edict", "Test Loot", "Runeclaw Bear"],
        ),
        Spec::default(),
    );
    cast(&mut d, P0, "Test Tokens", &[]);
    cast(&mut d, P0, "Test Edict", &[]);
    cast(&mut d, P0, "Test Loot", &[]);
    assert!(in_graveyard(&d, P0, "Runeclaw Bear").is_none());
    let c = |k| counters(&d, "Test Ledger", k);
    assert_eq!((c("time"), c("charge"), c("age")), (0, 3, 1));
}

// ---------------------------------------------------------------------------------------------
// Trigger modifiers, once each turn

/// "Creatures entering don't cause abilities to trigger" keeps delayed triggered abilities from
/// triggering too: they are triggered abilities.
/// CR: 603.7, 603.2
#[test]
fn suppression_applies_to_delayed_triggers() {
    let src = r#"(card "Test Orb" (cost {0}) (types artifact)
  (static (trigger-mod (enters _ creature) (suppress))))"#
        .to_string()
        + &instant("Omen", "(delayed (enters _ creature) :this-turn (gain-life you 1))")
        + &instant("Drop", "(move (cards-in you hand creature) :to battlefield)");
    let mut d = two(&src, side(vec!["Test Orb"], vec!["Test Omen", "Test Drop", "Runeclaw Bear"]), Spec::default());
    cast(&mut d, P0, "Test Omen", &[]);
    cast(&mut d, P0, "Test Drop", &[]);
    assert!(named(&d, "Runeclaw Bear").is_some());
    assert_eq!(d.game.life(P0), 20);
}

/// "An ability of a permanent you control triggers an additional time": two such effects make it
/// three times; another player's abilities and a delayed ability the permanent created aren't
/// affected; "triggers only once each turn" still holds; suppression wins.
/// CR: 603.2d
#[test]
fn additional_triggers() {
    let src = r#"(card "Test Twin" (cost {0}) (types artifact)
  (static (trigger-mod (enters _ creature) :of (permanents (controlled-by you)) (additional 1))))
(card "Test Mute" (cost {0}) (types artifact) (static (trigger-mod (enters _ creature) (suppress))))
(card "Test Bell" (cost {0}) (types enchantment) (triggered (enters _ creature) (gain-life you 1)))
(card "Test Shy Bell" (cost {0}) (types enchantment)
  (triggered (enters _ creature) :once-each-turn (gain-life you 100)))
(card "Test Seer" (cost {0}) (types artifact)
  (activated (cost) (delayed (enters _ creature) :this-turn (draw you 1))))"#
        .to_string()
        + &instant("Token", "(create-tokens 1 (token \"Test Goblin\" (types creature) (pt 1 1)))");
    let mut d = two(
        &src,
        side(
            vec!["Test Twin", "Test Twin", "Test Bell", "Test Shy Bell", "Test Seer"],
            vec!["Test Token", "Test Token", "Test Mute"],
        ),
        side(vec!["Test Bell"], vec![]),
    );
    let seer = perm(&d, "Test Seer");
    activate(&mut d, P0, seer, &[]);
    let before = hand(&d, P0);
    cast(&mut d, P0, "Test Token", &[]);
    assert_eq!((d.game.life(P0), d.game.life(P1)), (123, 21));
    assert_eq!(hand(&d, P0), before, "the delayed ability once");
    cast(&mut d, P0, "Test Mute", &[]);
    cast(&mut d, P0, "Test Token", &[]);
    assert_eq!((d.game.life(P0), d.game.life(P1)), (123, 21), "suppressed");
}

/// A permanent that makes "a creature dying" trigger abilities twice dies with the creature:
/// leaving the battlefield looks back, with the continuous effects just before the event.
/// CR: 603.10, 603.10a, 603.2d
#[test]
fn a_trigger_modifier_dying_too_looks_back() {
    let src = r#"(card "Test Teysa" (cost {0}) (types creature) (pt 2 4)
  (static (trigger-mod (dies _ creature) :of (permanents (controlled-by you)) (additional 1))))
(card "Test Mourner" (cost {0}) (types enchantment)
  (triggered (dies _ any) (gain-life you 1)))"#
        .to_string()
        + &wrath();
    let mut d =
        two(&src, side(vec!["Test Teysa", "Runeclaw Bear", "Test Mourner"], vec!["Test Wrath"]), Spec::default());
    cast(&mut d, P0, "Test Wrath", &[]);
    assert_eq!(d.game.life(P0), 24);
}

/// "Triggers only once each turn": once a turn for two simultaneous events and after a change of
/// control, again the next turn; a permanent that left and came back is a new object, whose
/// ability hasn't triggered.
/// CR: 603.2, 400.7
#[test]
fn once_each_turn() {
    let src = r#"(card "Test Bell" (cost {0}) (types artifact)
  (triggered (gains-life (players)) :once-each-turn (put-counters you energy 1)))"#
        .to_string()
        + &instant("Sip", "(gain-life you 1)")
        + &instant("Both", "(together (for-each p (players) (gain-life p 1)))")
        + &instant("Blink", "(as e (exile (permanents artifact))) (move e :to battlefield :under owner)")
        + &steal();
    let mut d = two(
        &src,
        side(vec!["Test Bell"], vec!["Test Both", "Test Sip", "Test Sip"]),
        side(vec![], vec!["Test Steal", "Test Blink", "Test Sip", "Test Sip"]),
    );
    let energy = |d: &Driver| player_counters(d, "energy");
    cast(&mut d, P0, "Test Both", &[]);
    assert_eq!(energy(&d), [1, 0], "two gains at once");
    let bell = perm(&d, "Test Bell");
    cast(&mut d, P1, "Test Steal", &[obj(bell)]);
    cast(&mut d, P0, "Test Sip", &[]);
    assert_eq!(energy(&d), [1, 0], "already this turn");
    cast(&mut d, P1, "Test Blink", &[]);
    cast(&mut d, P0, "Test Sip", &[]);
    assert_eq!(energy(&d), [2, 0], "a new object, its owner's");
    to_main(&mut d, 2, P1);
    cast(&mut d, P1, "Test Sip", &[]);
    cast(&mut d, P1, "Test Sip", &[]);
    assert_eq!(energy(&d), [3, 0]);
}

// ---------------------------------------------------------------------------------------------
// one-or-more

/// `one-or-more … :each-player`: once for each player of the batch, `:count` that player's
/// events; without `:each-player`, once in all.
/// CR: 603.2c
#[test]
fn one_or_more_damage_counted_for_each_player() {
    let src = r#"(card "Test Scribe" (cost {0}) (types enchantment)
  (triggered (one-or-more (dealt-damage :source (_ creature) :to-player (p (players))) :each-player :count n)
    (put-counters p energy n) (put-counters this charge 1))
  (triggered (one-or-more (dealt-damage :source (_ creature) :to-player (_ (opponents))) :count n)
    (put-counters this time n) (put-counters this age 1))
  (triggered (one-or-more (enters _ creature) :count n) (gain-life you n)))
(card "Test Goblins" (cost {0}) (types artifact)
  (activated (cost) (together
    (for-each p (players) (create-tokens 1 (token "Test Goblin" (types creature) (pt 1 1)) :under p))
    (create-tokens 1 (token "Test Orc" (types creature) (pt 1 1))))))"#
        .to_string()
        + &instant(
            "Sting",
            "(together (for-each c (permanents creature) (for-each q (players) (damage c 1 q))) (damage this 1 you))",
        );
    let mut d = many(
        &src,
        vec![side(vec!["Test Scribe", "Test Goblins"], vec!["Test Sting"]), Spec::default(), Spec::default()],
    );
    let g = perm(&d, "Test Goblins");
    activate(&mut d, P0, g, &[]);
    assert_eq!(d.game.life(P0), 24, "four creatures, one trigger");
    cast(&mut d, P0, "Test Sting", &[]);
    assert_eq!(player_counters(&d, "energy"), [4, 4, 4], "the spell's own damage isn't a creature's");
    let c = |k| counters(&d, "Test Scribe", k);
    assert_eq!((c("charge"), c("time"), c("age")), (3, 8, 1));
}

// ---------------------------------------------------------------------------------------------
// Delayed triggers

/// `:once` triggers the next time only, `:this-turn` each time until the turn ends, `:forever` for
/// the rest of the game; all of them belong to the player who created them.
/// CR: 603.7, 603.7a, 603.7b, 603.7d
#[test]
fn delayed_lifetimes() {
    let src = instant("Once", "(delayed (gains-life (opponents)) :once (put-counters you energy 1))")
        + &instant("Turn", "(delayed (gains-life (opponents)) :this-turn (put-counters you poison 1))")
        + &instant("Ever", "(delayed (gains-life (opponents)) :forever (put-counters you experience 1))")
        + &instant("Sip", "(gain-life you 1)")
        + "(card \"Test Flask\" (cost {0}) (types artifact) (activated (cost) (gain-life you 1)))";
    let mut d = two(
        &src,
        side(vec!["Test Flask"], vec![]),
        side(vec![], vec!["Test Once", "Test Turn", "Test Ever", "Test Sip"]),
    );
    let c = |d: &Driver| {
        let n = |k: &str| {
            let v = player_counters(d, k);
            assert_eq!(v[0], 0);
            v[1]
        };
        (n("energy"), n("poison"), n("experience"))
    };
    let flask = perm(&d, "Test Flask");
    activate(&mut d, P0, flask, &[]);
    for n in ["Test Once", "Test Turn", "Test Ever", "Test Sip"] {
        cast(&mut d, P1, n, &[]);
    }
    assert_eq!(c(&d), (0, 0, 0), "before they were created, and their controller's own gain");
    activate(&mut d, P0, flask, &[]);
    activate(&mut d, P0, flask, &[]);
    assert_eq!(c(&d), (1, 2, 2));
    to_main(&mut d, 2, P1);
    activate(&mut d, P0, flask, &[]);
    assert_eq!((c(&d).0, c(&d).1), (1, 2));
    assert_eq!(c(&d).2, 3);
}

// ---------------------------------------------------------------------------------------------
// Exert

const EXERT: &str = r#"(card "Test Runner" (cost {0}) (types creature) (pt 2 2)
  (static (affect this (may-exert-as-attacks)))
  (triggered (performs _ (is this) :action exert) (gain-life you 1)))
(card "Test Watcher" (cost {0}) (types creature) (pt 0 1)
  (triggered (performs _ (and creature (controlled-by you)) :action exert) (put-counters you energy 1)))
(card "Test Pump" (cost {0}) (types creature) (pt 1 1)
  (activated (cost (tap) (exert)) (gain-life you 2)))"#;

fn tapped(d: &Driver, o: ObjectId) -> bool {
    d.game.view(Audience::Omniscient).battlefield.iter().find(|x| x.id == o).is_some_and(|x| x.tapped)
}

/// "You may exert this creature as it attacks. When you do, …": its controller is asked as it is
/// declared an attacker; exerted, the linked trigger and "whenever you exert a creature" trigger,
/// and it doesn't untap during its controller's next untap step, only the one after; not exerted,
/// nothing triggers and it untaps as usual.
/// CR: 701.43a, 701.43d, 508.1g, 607.2h
#[test]
fn exert_as_it_attacks() {
    for yes in [true, false] {
        let mut d = two(EXERT, side(vec!["Test Runner", "Test Watcher"], vec![]), Spec::default());
        d.pass_until(|g| matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Declare(DeclareKind::Attackers))));
        let runner = perm(&d, "Test Runner");
        d.answer(Response::Attack { attacker: runner, defender: P1 });
        d.answer(Response::Done);
        assert!(
            matches!(d.game.pending().map(|p| &p.kind), Some(DecisionKind::YesNo { reason: Reason::Exert(o) }) if *o == runner),
            "asked whether to exert it"
        );
        assert_eq!(d.game.pending().map(|p| p.decider), Some(P0));
        d.answer(Response::Bool(yes));
        d.pass_until(|g| g.step() == Some(Step::EndOfCombat));
        assert_eq!(d.game.life(P0), if yes { 21 } else { 20 }, "the linked trigger");
        assert_eq!(player_counters(&d, "energy")[0], u32::from(yes), "whenever you exert a creature");
        to_main(&mut d, 3, P0);
        assert_eq!(tapped(&d, runner), yes, "an exerted creature didn't untap");
        to_main(&mut d, 5, P0);
        assert!(!tapped(&d, runner), "it untaps in the untap step after");
    }
}

/// "{T}, Exert this creature: …": exerting is part of the cost; the creature stays tapped through
/// its controller's next untap step.
/// CR: 701.43a, 701.43b, 118.3
#[test]
fn exert_as_a_cost() {
    let mut d = two(EXERT, side(vec!["Test Pump", "Test Watcher"], vec![]), Spec::default());
    to_main(&mut d, 1, P0);
    let pump = perm(&d, "Test Pump");
    activate(&mut d, P0, pump, &[]);
    assert_eq!(d.game.life(P0), 22);
    assert_eq!(player_counters(&d, "energy")[0], 1, "whenever you exert a creature");
    to_main(&mut d, 3, P0);
    assert!(tapped(&d, pump), "exerted: not untapped");
    to_main(&mut d, 5, P0);
    assert!(!tapped(&d, pump));
}

/// `(untaps x PRED :untap-step-of P)`: "creatures don't untap during target player's next untap
/// step": that player's untap step only, whoever controls the creature; another player's creatures
/// untap in their own.
/// CR: 502.3, 611.2
#[test]
fn untap_step_of_a_player() {
    let src = instant("Sleep", "(tap (permanents creature))")
        + &instant(
            "Beam",
            "(target p (players)) (effect (:through-next-untap-of p) (forbid (untaps _ creature :untap-step-of p)))",
        );
    let mut d =
        two(&src, side(vec!["Runeclaw Bear"], vec!["Test Sleep", "Test Beam"]), side(vec!["Runeclaw Bear"], vec![]));
    let mine = d.find(P0, "Runeclaw Bear", true);
    let theirs = d.find(P1, "Runeclaw Bear", true);
    cast(&mut d, P0, "Test Sleep", &[]);
    cast(&mut d, P0, "Test Beam", &[TargetChoice::Player(P1)]);
    assert!(tapped(&d, mine) && tapped(&d, theirs));
    to_main(&mut d, 2, P1);
    assert!(tapped(&d, theirs), "not in that player's next untap step");
    to_main(&mut d, 3, P0);
    assert!(!tapped(&d, mine), "another player's untap step: untaps");
    to_main(&mut d, 4, P1);
    assert!(!tapped(&d, theirs), "the one after: untaps");
}

/// A delayed ability's intervening "if" (`:if`): when its event happens and the condition is
/// false, it doesn't trigger at all, so a `:once` ability is still waiting and triggers the next
/// time the condition holds (an `if` in its body would have triggered, done nothing, and ended).
/// CR: 603.4, 603.7, 603.7b
#[test]
fn delayed_intervening_if() {
    let src =
        instant("Omen", "(delayed (gains-life (opponents)) :once :if (>= (life you) 21) (put-counters you energy 1))")
            + &instant("Sip", "(gain-life you 1)")
            + "(card \"Test Flask\" (cost {0}) (types artifact) (activated (cost) (gain-life you 1)))";
    let mut d = two(&src, side(vec!["Test Flask"], vec![]), side(vec![], vec!["Test Omen", "Test Sip"]));
    let flask = perm(&d, "Test Flask");
    cast(&mut d, P1, "Test Omen", &[]);
    activate(&mut d, P0, flask, &[]);
    assert_eq!(player_counters(&d, "energy")[1], 0, "at 20 life it didn't trigger");
    cast(&mut d, P1, "Test Sip", &[]);
    activate(&mut d, P0, flask, &[]);
    assert_eq!(player_counters(&d, "energy")[1], 1, "still waiting, it triggers at 21");
    activate(&mut d, P0, flask, &[]);
    assert_eq!(player_counters(&d, "energy")[1], 1, "once");
}

/// `:next-turn`: the next turn, whoever's it is, and no later one; not the rest of this turn.
/// CR: 603.7
#[test]
fn delayed_next_turn_only() {
    let src = instant("Omen", "(delayed (step-begins end) :next-turn (gain-life you 1))");
    let mut d = many(&src, vec![side(vec![], vec!["Test Omen"]), Spec::default(), Spec::default()]);
    cast(&mut d, P0, "Test Omen", &[]);
    to_main(&mut d, 2, P1);
    assert_eq!(d.game.life(P0), 20, "this turn's end step");
    to_main(&mut d, 3, P2);
    assert_eq!(d.game.life(P0), 21);
    to_main(&mut d, 4, P0);
    assert_eq!(d.game.life(P0), 21);
}

/// "When a creature next dies, you gain life equal to its power": two die at once, and the
/// delayed ability's controller chooses which of them it triggers for.
/// CR: 603.7b
#[test]
fn delayed_once_chooses_among_simultaneous_events() {
    let src = r#"(card "Test Giant" (cost {0}) (types creature) (pt 5 5))"#.to_string()
        + &instant("Omen", "(delayed (dies x any) :once (gain-life you (power x)))")
        + &wrath();
    let mut d = two(&src, side(vec!["Runeclaw Bear", "Test Giant"], vec!["Test Omen", "Test Wrath"]), Spec::default());
    cast(&mut d, P0, "Test Omen", &[]);
    cast_and_pass(&mut d, P0, "Test Wrath", &[]);
    assert!(!matches!(d.pending(), DecisionKind::Priority), "P0 is asked which creature");
    assert_eq!(d.decider(), P0);
}

/// A delayed ability about an object: the object that left and came back is another object.
/// CR: 603.7c, 400.7
#[test]
fn delayed_about_an_object_that_came_back() {
    let src = r#"(card "Test Bell" (cost {0}) (types artifact)
  (activated (cost) (target t (permanents creature))
    (delayed (moves _ (is t) :from battlefield) :forever (gain-life you 1))))"#
        .to_string()
        + &instant("Blink", "(as e (exile (permanents creature))) (move e :to battlefield)");
    let mut d = two(&src, side(vec!["Test Bell", "Runeclaw Bear"], vec!["Test Blink", "Test Blink"]), Spec::default());
    let (bell, bear) = (perm(&d, "Test Bell"), perm(&d, "Runeclaw Bear"));
    activate(&mut d, P0, bell, &[obj(bear)]);
    cast(&mut d, P0, "Test Blink", &[]);
    assert_eq!(d.game.life(P0), 21);
    cast(&mut d, P0, "Test Blink", &[]);
    assert_eq!(d.game.life(P0), 21);
}

// ---------------------------------------------------------------------------------------------
// State triggers, intervening ifs

/// The rule's own example: "Whenever you have no cards in hand" triggers during the resolution of
/// "Discard your hand, then draw that many cards", the hand being momentarily empty.
/// CR: 603.8
#[test]
fn state_trigger_during_a_resolution() {
    let src = r#"(card "Test Beggar" (cost {0}) (types artifact)
  (triggered (state (= (count (cards-in you hand)) 0)) (gain-life you 1)))"#
        .to_string()
        + &instant("Wheel", "(let n (count (cards-in you hand))) (discard (cards-in you hand)) (draw you n)");
    let mut d = two(&src, side(vec!["Test Beggar"], vec!["Test Wheel"]), Spec::default());
    let before = hand(&d, P0);
    cast(&mut d, P0, "Test Wheel", &[]);
    assert_eq!(hand(&d, P0), before - 1);
    assert_eq!(d.game.life(P0), 21);
}

/// A state trigger doesn't trigger again while it is on the stack, and does as soon as it has
/// left it if the state still holds; two permanents with the same ability are independent.
/// CR: 603.8
#[test]
fn state_trigger_again_after_it_resolved() {
    let src = r#"(card "Test Urn" (cost {0}) (types artifact)
  (triggered (state (< (counters this charge) 3)) (put-counters this charge 1) (gain-life you 1)))"#
        .to_string()
        + &instant("Drop", "(move (cards-in you hand artifact) :to battlefield)");
    let mut d = two(&src, Spec::default(), side(vec![], vec!["Test Drop", "Test Urn", "Test Urn"]));
    give_priority(&mut d, P1);
    d.cast(P1, "Test Drop", &[], vec![]);
    let mut deepest = 0;
    d.pass_until(|g| {
        deepest = deepest.max(g.stack_len());
        settled(g)
    });
    assert_eq!(deepest, 2, "one of each on the stack at a time");
    assert_eq!(d.game.life(P1), 26, "three times each, then the state no longer holds");
}

/// An emblem's state trigger: an emblem's abilities function in the command zone.
/// CR: 114.4, 603.8
#[test]
fn state_trigger_of_an_emblem() {
    let src = instant(
        "Crown",
        "(create-emblem (emblem \"Test Emblem\" (triggered (state (< (life you) 10)) (gain-life you 10))))",
    ) + &instant("Drain", "(lose-life you 15)");
    let mut d = two(&src, side(vec![], vec!["Test Crown", "Test Drain"]), Spec::default());
    cast(&mut d, P0, "Test Crown", &[]);
    cast(&mut d, P0, "Test Drain", &[]);
    assert_eq!(d.game.life(P0), 15);
}

/// An intervening "if" is checked as it triggers and as it resolves, with the event's own values.
/// CR: 603.4
#[test]
fn intervening_if_both_times() {
    let src = r#"(card "Test Judge" (cost {0}) (types enchantment)
  (triggered (gains-life p (players) :amount n) :if (and (> n 2) (> (life p) 25)) (draw you 1)))"#
        .to_string()
        + &instant("Big", "(gain-life you 6)")
        + &instant("Small", "(gain-life you 2)")
        + &instant("Drain", "(for-each p (opponents) (lose-life p 10))");
    let mut d = two(
        &src,
        side(vec!["Test Judge"], vec!["Test Big", "Test Big", "Test Small"]),
        side(vec![], vec!["Test Drain"]),
    );
    let start = hand(&d, P0);
    cast(&mut d, P0, "Test Big", &[]);
    assert_eq!(hand(&d, P0), start, "26 life, gained 6");
    cast(&mut d, P0, "Test Small", &[]);
    assert_eq!(hand(&d, P0), start - 1, "gained 2 only");
    cast_and_pass(&mut d, P0, "Test Big", &[]);
    assert_eq!(d.game.stack_len(), 1, "34 life: it triggers");
    cast(&mut d, P1, "Test Drain", &[]);
    assert_eq!((d.game.life(P0), hand(&d, P0)), (24, start - 2), "24 as it would resolve");
}

// ---------------------------------------------------------------------------------------------
// Replacements and preventions

/// "Creatures enter tapped" of a creature doesn't affect itself as it enters (Orb of Dreams):
/// only effects that affect just that permanent come from it. Creatures entering with it
/// aren't affected either.
/// CR: 614.12
#[test]
fn a_general_enters_replacement_doesnt_affect_its_source() {
    let src = r#"(card "Test Warden" (cost {0}) (types creature) (pt 1 1)
  (static (replace (enters _ creature) (modify tapped)))
  (static (replace (enters _ (is this)) (modify (with-counters charge 2)))))"#
        .to_string()
        + &instant("Drop", "(move (cards-in you hand creature) :to battlefield)")
        + &instant("Token", "(create-tokens 1 (token \"Test Goblin\" (types creature) (pt 1 1)))");
    let mut d =
        two(&src, side(vec![], vec!["Test Drop", "Test Warden", "Runeclaw Bear", "Test Token"]), Spec::default());
    cast(&mut d, P0, "Test Drop", &[]);
    cast(&mut d, P0, "Test Token", &[]);
    let v = d.game.view(Audience::Omniscient);
    let tapped = |n: &str| v.battlefield.iter().find(|o| o.id == perm(&d, n)).unwrap().tapped;
    assert_eq!(counters(&d, "Test Warden", "charge"), 2, "its own");
    assert!(!tapped("Runeclaw Bear"), "entered with it");
    assert!(tapped("Test Goblin"), "entered later");
    assert!(!tapped("Test Warden"), "doesn't affect itself");
}

/// Unpreventable damage doesn't reduce a "prevent the next N damage" shield, nor end it.
/// CR: 615.12, 615.7
#[test]
fn unpreventable_damage_leaves_the_shield() {
    let src =
        instant("Shield", "(effect (:next-time :this-turn) (prevent (dealt-damage :to-player (_ you)) :amount 3))")
            + &instant("Combust", "(damage this 2 you :unpreventable)")
            + &instant("Burn", "(damage this 4 you)");
    let mut d = two(&src, side(vec![], vec!["Test Shield", "Test Combust", "Test Burn"]), Spec::default());
    cast(&mut d, P0, "Test Shield", &[]);
    cast(&mut d, P0, "Test Combust", &[]);
    assert_eq!(d.game.life(P0), 18);
    cast(&mut d, P0, "Test Burn", &[]);
    assert_eq!(d.game.life(P0), 17, "3 of 4 prevented");
}

/// "Prevent the next 3 damage … this turn", with an additional effect: the shield keeps its
/// remainder.
/// CR: 615.5, 615.7
#[test]
fn a_shield_with_an_additional_effect_keeps_its_remainder() {
    let src = instant(
        "Shield",
        "(effect (:next-time :this-turn) (prevent (dealt-damage :to-player (_ you)) :amount 3 :then (draw you prevented)))",
    ) + &instant("Sting", "(damage this 1 you)")
        + &instant("Burn", "(damage this 4 you)");
    let mut d = two(&src, side(vec![], vec!["Test Shield", "Test Sting", "Test Burn"]), Spec::default());
    cast(&mut d, P0, "Test Shield", &[]);
    let before = hand(&d, P0);
    cast(&mut d, P0, "Test Sting", &[]);
    assert_eq!((d.game.life(P0), hand(&d, P0)), (20, before));
    cast(&mut d, P0, "Test Burn", &[]);
    assert_eq!((d.game.life(P0), hand(&d, P0)), (18, before + 1), "2 left of the shield");
}

/// Damage from two sources at the same time to a shielded player: the player chooses which damage
/// the shield prevents.
/// CR: 615.7
#[test]
fn a_shield_against_two_sources_asks_which_damage() {
    let src = r#"(card "Test Vampire" (cost {0}) (types creature) (pt 2 2) (keyword lifelink))
(card "Test Brute" (cost {0}) (types creature) (pt 2 2))"#
        .to_string()
        + &instant("Shield", "(effect (:next-time :this-turn) (prevent (dealt-damage :to-player (_ you)) :amount 2))")
        + &instant("Sting", "(together (for-each q (opponents) (for-each c (permanents creature) (damage c 2 q))))");
    let mut d =
        two(&src, side(vec!["Test Vampire", "Test Brute"], vec!["Test Sting"]), side(vec![], vec!["Test Shield"]));
    cast(&mut d, P1, "Test Shield", &[]);
    cast_and_pass(&mut d, P0, "Test Sting", &[]);
    assert!(!matches!(d.pending(), DecisionKind::Priority), "which damage is prevented?");
    assert_eq!(d.decider(), P1, "the shielded player's choice");
}

/// Two effects that change the mana a player would add, on another player's turn: the player
/// getting the mana chooses the order.
/// CR: 616.1, 616.1e
#[test]
fn the_player_getting_the_mana_orders_the_replacements() {
    let src = r#"(card "Test Double" (cost {0}) (types enchantment)
  (static (replace (adds-mana you :amount n :tapped-for-mana) (modify (amount (* 2 n))))))
(card "Test Plus" (cost {0}) (types enchantment)
  (static (replace (adds-mana you :amount n :tapped-for-mana) (modify (amount (+ 1 n))))))"#;
    let mut d = two(src, Spec::default(), side(vec!["Test Double", "Test Plus", "Forest"], vec![]));
    give_priority(&mut d, P1);
    let tap = legal(&d).into_iter().find(|r| matches!(r, Response::ActivateMana { .. })).unwrap();
    d.answer(tap);
    assert!(matches!(d.pending(), DecisionKind::ChooseNumber { reason: Reason::Replacement { .. }, .. }));
    assert_eq!(d.decider(), P1, "the affected player");
}

/// Two effects on the same damage: the player it would be dealt to chooses which applies first,
/// and each applies once; the same effect twice applies twice.
/// CR: 616.1, 616.1e, 614.5
#[test]
fn the_damaged_player_orders_the_replacements() {
    let src = r#"(card "Test Double" (cost {0}) (types enchantment)
  (static (replace (dealt-damage :amount n) (modify (amount (* 2 n))))))
(card "Test Plus" (cost {0}) (types enchantment)
  (static (replace (dealt-damage :amount n) (modify (amount (+ 1 n))))))"#
        .to_string()
        + &instant("Burn", "(target q (players)) (damage this 3 q)");
    for (first, expect) in [("Test Double", 13), ("Test Plus", 12)] {
        let mut d = many(
            &src,
            vec![side(vec!["Test Double"], vec!["Test Burn"]), side(vec!["Test Plus"], vec![]), Spec::default()],
        );
        cast_and_pass(&mut d, P0, "Test Burn", &[TargetChoice::Player(P2)]);
        let i = replacement_of(&d, perm(&d, first)).expect("a choice");
        assert_eq!(d.decider(), P2, "the damaged player");
        d.answer(Response::Number(i));
        d.pass_until(settled);
        assert_eq!(d.game.life(P2), expect, "{first} first");
    }
    let mut d = two(&src, side(vec!["Test Double", "Test Double"], vec!["Test Burn"]), Spec::default());
    cast(&mut d, P0, "Test Burn", &[TargetChoice::Player(P1)]);
    assert_eq!(d.game.life(P1), 8, "each of two doublers once");
}

/// The creature's controller, not its owner, chooses between "exile it instead" and "put it on the
/// bottom instead"; the other then does nothing: the object no longer goes to the graveyard.
/// CR: 616.1, 616.1f
#[test]
fn the_dying_creatures_controller_chooses() {
    let src = r#"(card "Test Peace" (cost {0}) (types enchantment)
  (static (replace (moves _ any :to graveyard) (modify (to exile)))))
(card "Test Root" (cost {0}) (types creature) (pt 1 1)
  (static (replace (moves _ (is this) :from battlefield :to graveyard) (modify (to library :bottom)))))"#
        .to_string()
        + &wrath()
        + &steal();
    for (pick, library) in [("Test Root", 1), ("Test Peace", 0)] {
        let mut d = many(
            &src,
            vec![
                side(vec!["Test Peace"], vec!["Test Wrath"]),
                side(vec!["Test Root"], vec![]),
                side(vec![], vec!["Test Steal"]),
            ],
        );
        let root = perm(&d, "Test Root");
        cast(&mut d, P2, "Test Steal", &[obj(root)]);
        let before = d.game.view(Audience::Omniscient).players[1].library;
        cast_and_pass(&mut d, P0, "Test Wrath", &[]);
        let i = replacement_of(&d, perm(&d, pick)).expect("a choice");
        assert_eq!(d.decider(), P2, "its controller, not its owner");
        d.answer(Response::Number(i));
        d.pass_until(settled);
        assert!(named(&d, "Test Root").is_none() && in_graveyard(&d, P1, "Test Root").is_none());
        assert_eq!(d.game.view(Audience::Omniscient).players[1].library, before + library, "{pick}");
    }
}

/// A copy effect as a permanent enters must be chosen before other replacements: entering as a
/// copy of something untapped, it never had "enters tapped" to apply (the rule's example).
/// CR: 616.1c, 616.1f
#[test]
fn entering_as_a_copy_comes_first() {
    let src = r#"(card "Test Essence" (cost {0}) (types creature) (pt 6 6)
  (static (replace (enters h (and creature (controlled-by you)))
    (as-enters (effect :forever (affect h (copy-of this)))))))
(card "Test Sentinel" (cost {0}) (types artifact creature) (pt 3 3)
  (static (replace (enters _ (is this)) (modify tapped))))"#;
    let mut d = two(src, side(vec!["Test Essence"], vec!["Test Sentinel"]), Spec::default());
    cast_and_pass(&mut d, P0, "Test Sentinel", &[]);
    if let DecisionKind::ChooseNumber { reason: Reason::Replacement { sources }, .. } = d.pending() {
        let essence = perm(&d, "Test Essence");
        let i = sources.iter().position(|&s| s != essence).unwrap();
        d.answer(Response::Number(i as u32));
    }
    d.pass_until(settled);
    let v = d.game.view(Audience::Omniscient);
    assert_eq!(v.battlefield.iter().filter(|o| d.game.chars(o.id).unwrap().name == "Test Essence").count(), 2);
    assert!(v.battlefield.iter().all(|o| !o.tapped), "an untapped copy");
}

/// `:may` asks the player it names for each event; declined, the event happens. `:if` is read when
/// each event would happen.
/// CR: 614.1, 614.6, 121.2
#[test]
fn optional_and_conditional_replacements() {
    let src = r#"(card "Test Choice" (cost {0}) (types enchantment)
  (static (replace (gains-life (opponents)) :may you (modify (amount 0)))))
(card "Test Drought" (cost {0}) (types enchantment)
  (static (replace (draws you) :if (< (life you) 20) (instead (gain-life you 1)))))"#
        .to_string()
        + &instant("Sip", "(gain-life you 3)")
        + &instant("Drain", "(lose-life you 2)")
        + &instant("Study", "(draw you 3)");
    let mut d = many(
        &src,
        vec![
            side(vec!["Test Drought"], vec!["Test Sip", "Test Sip", "Test Drain", "Test Drain", "Test Study"]),
            side(vec!["Test Choice"], vec![]),
            Spec::default(),
        ],
    );
    for (yes, life) in [(true, 20), (false, 23)] {
        cast_and_pass(&mut d, P0, "Test Sip", &[]);
        assert!(matches!(d.pending(), DecisionKind::YesNo { .. }), "{:?}", d.pending());
        assert_eq!(d.decider(), P1);
        d.answer(Response::Bool(yes));
        d.pass_until(settled);
        assert_eq!(d.game.life(P0), life);
    }
    for _ in 0..2 {
        cast(&mut d, P0, "Test Drain", &[]);
    }
    assert_eq!(d.game.life(P0), 19);
    let start = hand(&d, P0);
    // Each draw on its own: at 19 the first is a gain of 1 instead, then two cards are drawn.
    cast_and_pass(&mut d, P0, "Test Study", &[]);
    assert!(matches!(d.pending(), DecisionKind::YesNo { .. }), "P1 may replace the gain");
    d.answer(Response::Bool(false));
    d.pass_until(settled);
    assert_eq!((d.game.life(P0), hand(&d, P0)), (20, start - 1 + 2));
}

/// "If an opponent would lose life, they lose that much plus 1": damage's loss too, for each of
/// the effects whose opponent it is; a loss replaced by 0 is no loss, and nothing triggers.
/// CR: 119.3, 120.3a, 614.1
#[test]
fn replacing_a_loss_of_life() {
    let src = r#"(card "Test Wound" (cost {0}) (types enchantment)
  (static (replace (loses-life (opponents) :amount n) (modify (amount (+ 1 n))))))
(card "Test Balm" (cost {0}) (types enchantment)
  (static (replace (loses-life you) (modify (amount 0))))
  (triggered (loses-life you) (draw you 1)))"#
        .to_string()
        + &instant("Burn", "(together (for-each p (players) (damage this 2 p)))");
    let mut d = many(
        &src,
        vec![
            side(vec!["Test Wound"], vec!["Test Burn"]),
            side(vec!["Test Wound"], vec![]),
            side(vec!["Test Balm"], vec![]),
            Spec::default(),
        ],
    );
    let before = hand(&d, P2);
    cast_and_pass(&mut d, P0, "Test Burn", &[]);
    for _ in 0..10 {
        if settled(&d.game) {
            break;
        }
        let balm = replacement_of(&d, perm(&d, "Test Balm"));
        assert!(balm.is_none() || d.decider() == P2);
        d.answer(Response::Number(balm.unwrap_or(0)));
    }
    assert_eq!([d.game.life(P0), d.game.life(P1), d.game.life(P2), d.game.life(P3)], [17, 17, 20, 16]);
    assert_eq!(hand(&d, P2), before, "no loss, no trigger");
}

/// Damage redirected to its source's controller: it meets the effects on the new recipient, and is
/// dealt to that player by the same source.
/// CR: 614.9, 616.1f
#[test]
fn redirected_damage_meets_the_new_recipients_effects() {
    let src = r#"(card "Test Scapegoat" (cost {0}) (types enchantment)
  (static (replace (dealt-damage :source (s any) :to-player (_ you)) (modify (to-player (controller-of s))))))
(card "Test Plate" (cost {0}) (types enchantment)
  (static (prevent (dealt-damage :to-player (_ you)) :amount 1))
  (triggered (dealt-damage :source (_ any) :to-player (_ you) :amount n) (put-counters this charge n)))"#
        .to_string()
        + &instant("Burn", "(target q (players)) (damage this 3 q)");
    let mut d = two(&src, side(vec!["Test Plate"], vec!["Test Burn"]), side(vec!["Test Scapegoat"], vec![]));
    cast(&mut d, P0, "Test Burn", &[TargetChoice::Player(P1)]);
    assert_eq!((d.game.life(P0), d.game.life(P1)), (18, 20));
    assert_eq!(counters(&d, "Test Plate", "charge"), 2);
}

// ---------------------------------------------------------------------------------------------
// forbid

/// Forbidden life gain and draws with three players: only those the rule names; the rest of the
/// effect happens, and nothing triggers for what couldn't happen.
/// CR: 101.2, 614.17
#[test]
fn forbidding_events_of_opponents() {
    let src = r#"(card "Test Ban" (cost {0}) (types enchantment)
  (static (forbid (gains-life (opponents))) (forbid (draws (opponents)))))
(card "Test Double" (cost {0}) (types enchantment)
  (static (replace (gains-life (players) :amount n) (modify (amount (* 2 n)))))
  (triggered (gains-life (players)) (put-counters this charge 1))
  (triggered (draws (players)) (put-counters this time 1)))"#
        .to_string()
        + &instant("Gift", "(for-each p (players) (gain-life p 3) (draw p 1) (lose-life p 1))");
    let mut d =
        many(&src, vec![side(vec!["Test Double"], vec!["Test Gift"]), side(vec!["Test Ban"], vec![]), Spec::default()]);
    let before = [hand(&d, P0), hand(&d, P1), hand(&d, P2)];
    let seen = |d: &Driver| [counters(d, "Test Double", "charge"), counters(d, "Test Double", "time")];
    let start = seen(&d);
    cast(&mut d, P0, "Test Gift", &[]);
    assert_eq!([d.game.life(P0), d.game.life(P1), d.game.life(P2)], [19, 25, 19]);
    assert_eq!([hand(&d, P0), hand(&d, P1), hand(&d, P2)], [before[0] - 1, before[1] + 1, before[2]]);
    assert_eq!(seen(&d), [start[0] + 1, start[1] + 1]);
}

/// Creature cards can't enter from graveyards: they stay there; other cards and other zones aren't
/// affected, and nothing triggers for them.
/// CR: 101.2, 614.17
#[test]
fn forbidding_entering_from_graveyards() {
    let src = r#"(card "Test Cage" (cost {0}) (types artifact)
  (static (forbid (enters _ creature :from graveyard)))
  (triggered (enters _ any :from graveyard) (gain-life you 1))
  (triggered (enters _ any) (gain-life you 10)))
(card "Test Trinket" (cost {0}) (types artifact))"#
        .to_string()
        + &instant(
            "Return",
            "(move (union (objects graveyard (or artifact creature)) (cards-in you hand creature)) :to battlefield)",
        );
    let mut d = two(
        &src,
        Spec {
            battlefield: vec!["Test Cage"],
            hand: vec!["Test Return", "Elite Vanguard"],
            graveyard: vec!["Runeclaw Bear", "Test Trinket"],
            ..Spec::default()
        },
        Spec::default(),
    );
    cast(&mut d, P0, "Test Return", &[]);
    assert!(named(&d, "Runeclaw Bear").is_none() && in_graveyard(&d, P0, "Runeclaw Bear").is_some());
    assert!(named(&d, "Test Trinket").is_some() && named(&d, "Elite Vanguard").is_some());
    assert_eq!(d.game.life(P0), 41);
}

/// `untaps … :untap-step`: the untap step of the permanent's controller, whoever owns it; an
/// effect untaps it, and that triggers; a permanent already tapped or untapped doesn't become so.
/// CR: 502.3, 603.2e
#[test]
fn untap_step_prohibition_follows_control() {
    let src = r#"(card "Test Chain" (cost {0}) (types enchantment)
  (static (forbid (untaps _ creature :untap-step)))
  (triggered (untaps _ creature) (gain-life you 1))
  (triggered (becomes-tapped _ creature) (gain-life you 10)))"#
        .to_string()
        + &instant("Tap", "(tap (permanents creature))")
        + &instant("Untap", "(untap (permanents creature))")
        + &steal();
    let mut d = two(
        &src,
        side(vec!["Test Chain", "Runeclaw Bear"], vec!["Test Tap", "Test Tap"]),
        side(vec![], vec!["Test Steal", "Test Untap", "Test Untap"]),
    );
    let bear = perm(&d, "Runeclaw Bear");
    cast(&mut d, P0, "Test Tap", &[]);
    cast(&mut d, P0, "Test Tap", &[]);
    assert_eq!(d.game.life(P0), 30, "tapping a tapped creature is no event");
    cast(&mut d, P1, "Test Steal", &[obj(bear)]);
    to_main(&mut d, 2, P1);
    let tapped =
        |d: &Driver| d.game.view(Audience::Omniscient).battlefield.iter().find(|o| o.id == bear).unwrap().tapped;
    assert!(tapped(&d), "not in P1's untap step");
    cast(&mut d, P1, "Test Untap", &[]);
    cast(&mut d, P1, "Test Untap", &[]);
    assert!(!tapped(&d));
    assert_eq!(d.game.life(P0), 31);
}

// ---------------------------------------------------------------------------------------------
// Costs

/// Cost increases come before reductions, reductions touch generic mana only and stop at {0}, and
/// each rule reads the caster: {2}{G} with 1 more and 4 less costs {G}; an opponent's costs {3}{G}.
/// CR: 601.2f, 118.7a
#[test]
fn cost_changes_by_caster() {
    let src = r#"(card "Test Tax" (cost {0}) (types enchantment)
  (static (cost-increase spell 1) (cost-reduction (and spell (controlled-by you)) 4)))
(card "Test Beast" (cost {2}{G}) (types creature) (pt 1 1) (keyword flash))"#;
    for (forests, p0, p1) in [(0, false, false), (1, true, false), (3, true, false), (4, true, true)] {
        let lands = vec!["Forest"; forests];
        let mut b0 = lands.clone();
        b0.push("Test Tax");
        let mut d = two(src, side(b0, vec!["Test Beast"]), side(lands, vec!["Test Beast"]));
        let can = |d: &Driver, p: PlayerId| legal(d).contains(&Response::Cast(d.find(p, "Test Beast", false)));
        assert_eq!(can(&d, P0), p0, "P0 with {forests} Forests");
        give_priority(&mut d, P1);
        assert_eq!(can(&d, P1), p1, "P1 with {forests} Forests");
    }
}

/// `(cost-increase PRED (cost …))`: an additional cost of another kind (Terror of the Peaks's "spells
/// your opponents cast that target this creature cost an additional 3 life to cast"): the caster
/// pays it with the total cost; a spell that doesn't target it, or its controller's own, doesn't.
/// CR: 601.2f, 119.4
#[test]
fn additional_life_cost_for_targeting() {
    let src = r#"(card "Test Peak" (cost {0}) (types creature) (pt 5 4)
  (static (cost-increase (and spell (controlled-by (opponents)) (targets (is this))) (cost (pay-life 3)))))
(card "Test Other" (cost {0}) (types creature) (pt 2 2))
(card "Test Ping" (cost {R}) (types instant) (spell (target t (permanents creature)) (damage this 1 t)))"#;
    for (other, life) in [(false, 17), (true, 20)] {
        let mut d = two(src, side(vec!["Mountain"], vec!["Test Ping"]), side(vec!["Test Peak", "Test Other"], vec![]));
        let target = d.find(P1, if other { "Test Other" } else { "Test Peak" }, true);
        d.cast(P0, "Test Ping", &[TargetChoice::Object(target)], vec![]);
        assert_eq!(d.game.stack_len(), 1, "cast");
        assert_eq!(d.game.life(P0), life, "the caster paid (targeting the other: {other})");
    }
    // Its controller's own spell targeting it costs no life.
    let mut d = two(src, side(vec!["Test Peak"], vec![]), side(vec!["Mountain"], vec!["Test Ping"]));
    give_priority(&mut d, P1);
    let peak = d.find(P0, "Test Peak", true);
    d.cast(P1, "Test Ping", &[TargetChoice::Object(peak)], vec![]);
    assert_eq!(d.game.stack_len(), 1, "cast");
    assert_eq!(d.game.life(P1), 17, "P1 is an opponent of the Peak's controller: it pays");
    let mut d = two(src, side(vec!["Test Peak", "Mountain"], vec!["Test Ping"]), side(vec![], vec![]));
    let peak = d.find(P0, "Test Peak", true);
    d.cast(P0, "Test Ping", &[TargetChoice::Object(peak)], vec![]);
    assert_eq!(d.game.stack_len(), 1, "cast");
    assert_eq!(d.game.life(P0), 20, "its controller's own spell: no life");
}

/// A reduction by a negative number is a reduction by zero, not an increase.
/// CR: 107.1b, 601.2f
#[test]
fn a_negative_reduction_is_zero() {
    let src = r#"(card "Test Weak" (cost {0}) (types creature) (pt -1 2)
  (static (cost-reduction (and spell (controlled-by you)) (power this))))
(card "Test Beast" (cost {1}{G}) (types creature) (pt 1 1) (keyword flash))"#;
    for (forests, castable) in [(1, false), (2, true)] {
        let mut b0 = vec!["Forest"; forests];
        b0.push("Test Weak");
        let d = two(src, side(b0, vec!["Test Beast"]), side(vec![], vec![]));
        let can = legal(&d).contains(&Response::Cast(d.find(P0, "Test Beast", false)));
        assert_eq!(can, castable, "{forests} Forests");
    }
}

/// `ability-cost-reduction … :min-one`: the mana in the cost isn't reduced to less than one mana,
/// a cost of {0} isn't raised to one, colored mana counts as the one; without it, to nothing. Only
/// the sources it names.
/// CR: 602.2b, 118.7a, 601.2f
#[test]
fn ability_cost_reduction_min_one() {
    let abilities = r#"(card "Test Three" (cost {0}) (types artifact) (activated (cost {3}) (gain-life you 1)))
(card "Test One" (cost {0}) (types artifact) (activated (cost {1}) (gain-life you 1)))
(card "Test Zero" (cost {0}) (types artifact) (activated (cost {0}) (gain-life you 1)))
(card "Test Mixed" (cost {0}) (types artifact) (activated (cost {2}{G}) (gain-life you 1)))
(card "Test Other" (cost {0}) (types enchantment) (activated (cost {3}) (gain-life you 1)))"#;
    let names = ["Test Three", "Test One", "Test Zero", "Test Mixed", "Test Other"];
    for (min, forests, can) in [
        (" :min-one", 0, [false, false, true, false, false]),
        (" :min-one", 1, [true, true, true, true, false]),
        ("", 0, [true, true, true, false, false]),
        ("", 1, [true, true, true, true, false]),
    ] {
        let src = format!(
            "{abilities}\n(card \"Test Anvil\" (cost {{0}}) (types enchantment)
               (static (ability-cost-reduction artifact 5{min})))"
        );
        let mut b = vec!["Forest"; forests];
        b.push("Test Anvil");
        b.extend(names);
        let d = two(&src, side(b, vec![]), Spec::default());
        let got: Vec<bool> = names
            .iter()
            .map(|n| {
                let id = perm(&d, n);
                legal(&d).iter().any(|r| matches!(r, Response::Activate { source, .. } if *source == id))
            })
            .collect();
        assert_eq!(got, can, "min {min:?}, {forests} Forests");
    }
}

// ---------------------------------------------------------------------------------------------
// Other patterns

/// `casts`: three players, the caster named by `:by`; a copy isn't cast; a countered spell was
/// cast; `:from` the zone it was cast from.
/// CR: 601.2a, 601.2i, 707.10
#[test]
fn casts_by_and_from() {
    let src = r#"(card "Test Scribe" (cost {0}) (types enchantment)
  (triggered (casts _ any :by (opponents)) (put-counters this charge 1))
  (triggered (casts _ any :from graveyard) (put-counters this time 1)))
(card "Test Echo" (cost {0}) (types instant) (spell (gain-life you 1)) (keyword flashback {0}))"#
        .to_string()
        + &instant("Fork", "(target t (spells any)) (copy-spell t)")
        + &instant("Negate", "(target t (spells any)) (counter t)");
    let mut d = many(
        &src,
        vec![
            side(vec!["Test Scribe"], vec!["Test Echo"]),
            side(vec![], vec!["Test Echo", "Test Fork"]),
            side(vec![], vec!["Test Negate"]),
        ],
    );
    let c = |d: &Driver| (counters(d, "Test Scribe", "charge"), counters(d, "Test Scribe", "time"));
    cast(&mut d, P0, "Test Echo", &[]);
    assert_eq!(c(&d), (0, 0));
    let again = in_graveyard(&d, P0, "Test Echo").unwrap();
    d.answer(Response::Cast(again));
    d.pay(vec![]);
    d.pass_until(settled);
    assert_eq!(c(&d), (0, 1), "flashback, the controller's own");
    give_priority(&mut d, P1);
    d.cast(P1, "Test Echo", &[], vec![]);
    let echo = d.game.view(Audience::Omniscient).stack.iter().find(|o| !o.ability).unwrap().id;
    give_priority(&mut d, P1);
    d.cast(P1, "Test Fork", &[obj(echo)], vec![]);
    // Resolve down to the spell itself, with the copy gone.
    d.pass_until(|g| {
        g.stack_top() == Some(echo) && g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Priority))
    });
    assert_eq!(d.game.life(P1), 21, "the copy");
    give_priority(&mut d, P2);
    d.cast(P2, "Test Negate", &[obj(echo)], vec![]);
    d.pass_until(settled);
    assert_eq!(d.game.life(P1), 21, "the spell was countered");
    assert_eq!(c(&d), (3, 1), "three spells, not the copy");
}

/// `tokens-created` and `counters-put`: the amount of the one event, after replacements; 0 is no
/// event; counters a permanent enters with are put on it; tokens under another player.
/// CR: 111.1, 122.6, 614.1, 701.7a
#[test]
fn amounts_of_tokens_and_counters() {
    let src = r#"(card "Test Season" (cost {0}) (types enchantment)
  (static (replace (tokens-created you :amount n) (modify (amount (* 2 n)))))
  (static (replace (counters-put _ (controlled-by you) :amount n) (modify (amount (* 2 n))))))
(card "Test Scribe" (cost {0}) (types enchantment)
  (triggered (tokens-created p (players) :amount n) (put-counters p energy n))
  (triggered (counters-put _ creature :kind +1/+1 :amount n) (gain-life you n)))
(card "Test Hydra" (cost {0}) (types creature) (pt 0 1)
  (static (replace (enters _ (is this)) (modify (with-counters +1/+1 3)))))"#
        .to_string()
        + &instant(
            "Zero",
            "(create-tokens 0 (token \"Test Goblin\" (types creature) (pt 1 1))) (put-counters (permanents creature) +1/+1 0)",
        )
        + &instant(
            "Tokens",
            "(for-each p (players) (create-tokens 2 (token \"Test Goblin\" (types creature) (pt 1 1)) :under p))",
        );
    let mut d = many(
        &src,
        vec![
            side(vec!["Test Season", "Test Scribe"], vec!["Test Hydra", "Test Tokens", "Test Zero"]),
            Spec::default(),
            Spec::default(),
        ],
    );
    cast(&mut d, P0, "Test Hydra", &[]);
    assert_eq!((counters(&d, "Test Hydra", "+1/+1"), d.game.life(P0)), (6, 26));
    cast(&mut d, P0, "Test Zero", &[]);
    assert_eq!(d.game.life(P0), 26);
    cast(&mut d, P0, "Test Tokens", &[]);
    assert_eq!(player_counters(&d, "energy"), [4, 2, 2]);
}

/// "Whenever you gain life" with two lifelink creatures dealing damage at once: each source's
/// gain is its own event; a gain of 0 is none.
/// CR: 119.9, 120.3f, 510.2
#[test]
fn lifelink_of_two_creatures_gains_twice() {
    let src = r#"(card "Test Vampire" (cost {0}) (types creature) (pt 2 2) (keyword lifelink))
(card "Test Bat" (cost {0}) (types creature) (pt 3 1) (keyword lifelink))
(card "Test Mouse" (cost {0}) (types creature) (pt 0 1) (keyword lifelink))
(card "Test Scribe" (cost {0}) (types enchantment)
  (triggered (gains-life you :amount n) (put-counters this charge 1) (put-counters this time n)))"#
        .to_string()
        + &instant("Zero", "(gain-life you 0)");
    let mut d = two(
        &src,
        side(vec!["Test Vampire", "Test Bat", "Test Mouse", "Test Scribe"], vec!["Test Zero"]),
        Spec::default(),
    );
    cast(&mut d, P0, "Test Zero", &[]);
    let all: Vec<_> = ["Test Vampire", "Test Bat", "Test Mouse"].iter().map(|n| (perm(&d, n), P1)).collect();
    attack(&mut d, &all);
    d.pass_until(|g| g.step() == Some(Step::PostcombatMain) && settled(g));
    assert_eq!((counters(&d, "Test Scribe", "charge"), counters(&d, "Test Scribe", "time")), (2, 5));
}

/// Phasing: a permanent phased out has no abilities that trigger; phasing in isn't entering,
/// phasing out isn't leaving.
/// CR: 702.26b, 702.26d
#[test]
fn phased_out_permanents_dont_trigger() {
    let src = r#"(card "Test Bell" (cost {0}) (types artifact)
  (triggered (gains-life you) (put-counters this charge 1)))
(card "Test Ward" (cost {0}) (types enchantment)
  (triggered (enters _ any) (put-counters this time 1))
  (triggered (moves _ any :from battlefield) (put-counters this age 1)))"#
        .to_string()
        + &instant("Fade", "(phase-out (permanents artifact))")
        + &instant("Sip", "(gain-life you 1)");
    let mut d = two(&src, side(vec!["Test Bell", "Test Ward"], vec!["Test Fade", "Test Sip"]), side(vec![], vec![]));
    cast(&mut d, P0, "Test Fade", &[]);
    assert!(named(&d, "Test Bell").is_none());
    cast(&mut d, P0, "Test Sip", &[]);
    to_main(&mut d, 3, P0);
    assert_eq!(counters(&d, "Test Bell", "charge"), 0);
    assert_eq!((counters(&d, "Test Ward", "time"), counters(&d, "Test Ward", "age")), (0, 0));
}

/// "At the beginning of your upkeep": the source's controller as the step begins; stolen before
/// it, it is the thief's upkeep that counts. Left out `:of`, every player's.
/// CR: 603.2b, 503.1a
#[test]
fn step_begins_of_the_controller() {
    let src = r#"(card "Test Clock" (cost {0}) (types artifact)
  (triggered (step-begins upkeep :of you) (put-counters you energy 1))
  (triggered (step-begins upkeep) (put-counters (active-player) poison 1)))"#
        .to_string()
        + &steal();
    let mut d = many(&src, vec![side(vec!["Test Clock"], vec![]), Spec::default(), side(vec![], vec!["Test Steal"])]);
    let clock = perm(&d, "Test Clock");
    let (e0, p0) = (player_counters(&d, "energy"), player_counters(&d, "poison"));
    cast(&mut d, P2, "Test Steal", &[obj(clock)]);
    to_main(&mut d, 4, P0);
    let diff = |a: Vec<u32>, b: &[u32]| a.iter().zip(b).map(|(x, y)| x - y).collect::<Vec<_>>();
    assert_eq!(diff(player_counters(&d, "energy"), &e0), [0, 0, 1]);
    assert_eq!(diff(player_counters(&d, "poison"), &p0), [1, 1, 1]);
}

// ---------------------------------------------------------------------------------------------
// Replacements that keep what they replace

/// "If it would die, exile it instead": the creature leaves together with the others that die
/// (one batch), what the program binds is that creature alone, and the rest of the program runs
/// once they have left.
/// CR: 614.6, 603.2c, 700.4
#[test]
fn an_instead_move_happens_with_the_rest() {
    let src = r#"(card "Test Ghost" (cost {0}) (types creature) (pt 1 1)
  (static (replace (dies h (is this)) (instead (as e (move h :to exile)) (put-counters e time (count e))))))
(card "Test Watcher" (cost {0}) (types enchantment)
  (triggered (one-or-more (moves _ creature :from battlefield) :count n) :once-each-turn (gain-life you n)))"#
        .to_string()
        + &wrath();
    let mut d = many(
        &src,
        vec![
            side(vec!["Test Watcher", "Runeclaw Bear"], vec!["Test Wrath"]),
            side(vec!["Test Ghost", "Runeclaw Bear"], vec![]),
            side(vec!["Test Ghost"], vec![]),
        ],
    );
    cast(&mut d, P0, "Test Wrath", &[]);
    assert_eq!(d.game.life(P0), 24, "four at once");
    let v = d.game.view(Audience::Omniscient);
    let time: Vec<u32> = v.exile.iter().map(|o| o.counters.iter().map(|c| c.1).sum()).collect();
    assert_eq!(time, vec![1, 1], "one counter each");
}

/// "It enters tapped instead" as a program that moves it: the player it enters under, the
/// counters it enters with and the others entering with it are kept.
/// CR: 614.6, 614.1c, 122.6, 110.2a
#[test]
fn an_instead_move_onto_the_battlefield_keeps_how_it_enters() {
    let src = r#"(card "Test Mire" (cost {0}) (types enchantment)
  (static (replace (enters h (and creature (controlled-by you))) (instead (move h :to battlefield :tapped)))))
(card "Test Watcher" (cost {0}) (types enchantment)
  (triggered (one-or-more (enters _ (controlled-by you)) :count n) :once-each-turn (gain-life you n)))"#
        .to_string()
        + &instant("Raise", "(move (objects graveyard creature) :to battlefield :under you :with-counters charge 2)");
    let mut d = two(
        &src,
        Spec {
            battlefield: vec!["Test Mire", "Test Watcher"],
            hand: vec!["Test Raise"],
            graveyard: vec!["Elite Vanguard"],
            ..Spec::default()
        },
        Spec { graveyard: vec!["Runeclaw Bear"], ..Spec::default() },
    );
    cast(&mut d, P0, "Test Raise", &[]);
    for n in ["Runeclaw Bear", "Elite Vanguard"] {
        let id = perm(&d, n);
        assert_eq!(d.game.chars(id).unwrap().controller, P0, "{n}");
        assert_eq!(counters(&d, n, "charge"), 2, "{n}");
        let v = d.game.view(Audience::Omniscient);
        assert!(v.battlefield.iter().find(|o| o.id == id).unwrap().tapped, "{n}");
    }
    assert_eq!(d.game.life(P0), 22, "both at once");
}

/// "Return it to the battlefield under its owner's control": a stolen permanent flickered with
/// `:under (owner-of …)` returns to its owner, whoever controlled it; three players.
/// CR: 110.2a, 108.3, 400.7
#[test]
fn a_move_under_its_owner_returns_a_stolen_permanent_to_its_owner() {
    let src = steal()
        + &instant(
            "Home",
            "(target t (permanents creature)) (as e (exile t)) (move e :to battlefield :under (owner-of t))",
        );
    let mut d = many(
        &src,
        vec![side(vec![], vec!["Test Steal", "Test Home"]), side(vec!["Runeclaw Bear"], vec![]), Spec::default()],
    );
    let bear = perm(&d, "Runeclaw Bear");
    cast(&mut d, P0, "Test Steal", &[obj(bear)]);
    assert_eq!(d.game.chars(bear).unwrap().controller, P0, "stolen");
    cast(&mut d, P0, "Test Home", &[obj(bear)]);
    let back = perm(&d, "Runeclaw Bear");
    assert_ne!(back, bear, "a new object (400.7)");
    assert_eq!(d.game.chars(back).unwrap().controller, P1, "under its owner's control");
}

/// "Return those cards to the battlefield under their owners' control": `:under owner` puts each
/// card of a set under its own owner, all at once; three players.
/// CR: 110.2a, 108.3, 400.7
#[test]
fn a_move_under_owner_returns_each_card_of_a_set_to_its_owner() {
    let src =
        steal() + &instant("Scatter", "(as e (exile (permanents creature))) (move e :to battlefield :under owner)");
    let mut d = many(
        &src,
        vec![
            side(vec!["Elite Vanguard"], vec!["Test Steal", "Test Scatter"]),
            side(vec!["Runeclaw Bear"], vec![]),
            Spec::default(),
        ],
    );
    let bear = perm(&d, "Runeclaw Bear");
    cast(&mut d, P0, "Test Steal", &[obj(bear)]);
    cast(&mut d, P0, "Test Scatter", &[]);
    for (n, owner) in [("Runeclaw Bear", P1), ("Elite Vanguard", P0)] {
        assert_eq!(d.game.chars(perm(&d, n)).unwrap().controller, owner, "{n}");
    }
}

/// A move onto the battlefield that names no controller: the card enters under the control of the
/// player the effect instructs to put it there, the spell's controller (110.2a, 608.2c), not its
/// owner; three players.
/// CR: 110.2a, 608.2c
#[test]
fn a_bare_move_onto_the_battlefield_is_under_the_spells_controller() {
    let src = instant("Raise", "(target t (cards-in (players) graveyard creature)) (move t :to battlefield)");
    let mut d = many(
        &src,
        vec![
            side(vec![], vec!["Test Raise"]),
            Spec::default(),
            Spec { graveyard: vec!["Elite Vanguard"], ..Spec::default() },
        ],
    );
    let card = in_graveyard(&d, P2, "Elite Vanguard").unwrap();
    cast(&mut d, P0, "Test Raise", &[obj(card)]);
    let id = perm(&d, "Elite Vanguard");
    assert_eq!(d.game.chars(id).unwrap().controller, P0, "the spell's controller");
}

/// A permanent that no longer enters gets nothing it would have entered with.
/// CR: 614.6, 122.6
#[test]
fn a_move_redirected_from_the_battlefield_gets_no_counters() {
    for (h, action) in [("_", "(modify (to exile))"), ("h", "(instead (exile h))")] {
        let src = format!(
            "(card \"Test Priest\" (cost {{0}}) (types enchantment)
  (static (replace (enters {h} (and creature (owned-by you))) {action})))"
        ) + &instant("Raise", "(move (objects graveyard creature) :to battlefield :with-counters charge 2)");
        let mut d = two(
            &src,
            Spec {
                battlefield: vec!["Test Priest"],
                hand: vec!["Test Raise"],
                graveyard: vec!["Runeclaw Bear"],
                ..Spec::default()
            },
            Spec::default(),
        );
        cast(&mut d, P0, "Test Raise", &[]);
        let v = d.game.view(Audience::Omniscient);
        assert_eq!(v.exile.len(), 1, "{action}");
        assert!(v.exile[0].counters.is_empty(), "{action}");
    }
}

/// A spell exiled "instead of going to the graveyard as it resolves" still goes there as it
/// resolves: the pattern that asks so matches both effects' events.
/// CR: 608.2n, 614.6, 616.1
#[test]
fn an_instead_move_keeps_the_resolution() {
    let src = instant("Sip", "(gain-life you 1)")
        + r#"(card "Test Vault" (cost {0}) (types enchantment)
  (static (replace (moves h any :to graveyard :resolves) (instead (move h :to exile)))))"#
        + r#"(card "Test Echo" (cost {0}) (types enchantment)
  (triggered (moves _ any :to exile :resolves) (gain-life you 10)))"#;
    let mut d = two(&src, side(vec!["Test Vault", "Test Echo"], vec!["Test Sip"]), Spec::default());
    cast(&mut d, P0, "Test Sip", &[]);
    assert_eq!(d.game.view(Audience::Omniscient).exile.len(), 1);
    assert_eq!(d.game.life(P0), 31);
}

const RAIDER: &str = r#"(card "Test Horn" (cost {0}) (types artifact)
  (static (replace (enters _ (and creature (controlled-by you))) (modify attacking))))
(card "Test Raider" (cost {0}) (types creature) (pt 1 1)
  (triggered (attacks _ (is this)) (move (cards-in you hand creature) :to battlefield)))
(card "Test Giant" (cost {0}) (types creature) (pt 5 5))
(card "Test Idol" (cost {0}) (types creature) (pt 1 1)
  (static (affect this (remove-types creature))))
"#;

/// "Creatures you control enter attacking": the player it enters under chooses what it attacks; it
/// isn't tapped by it, and never attacked.
/// CR: 508.4, 506.3a, 508.3a
#[test]
fn enters_attacking_by_a_replacement() {
    let mut d = many(
        RAIDER,
        vec![side(vec!["Test Horn", "Test Raider"], vec!["Test Giant", "Test Idol"]), Spec::default(), Spec::default()],
    );
    let raider = perm(&d, "Test Raider");
    attack(&mut d, &[(raider, P1)]);
    d.pass_until(|g| g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Attacking { .. })));
    assert_eq!(d.decider(), P0);
    d.answer(Response::Target(TargetChoice::Player(P2)));
    d.pass_until(settled);
    let v = d.game.view(Audience::Omniscient);
    let of = |n: &str| v.battlefield.iter().find(|o| o.id == perm(&d, n)).unwrap();
    assert!(of("Test Giant").attacking && !of("Test Giant").tapped);
    assert!(!of("Test Idol").attacking, "not a creature");
    d.pass_until(|g| g.step() == Some(Step::PostcombatMain));
    assert_eq!((d.game.life(P1), d.game.life(P2)), (19, 15));
}

/// `(modify tapped attacking)`: both. Outside combat it enters tapped only.
/// CR: 508.4, 614.1d
#[test]
fn enters_tapped_and_attacking() {
    let src = RAIDER.replace("(modify attacking)", "(modify tapped attacking)")
        + &instant("Drop", "(move (cards-in you hand creature) :to battlefield)");
    let mut d = two(
        &src,
        side(vec!["Test Horn", "Test Raider"], vec!["Test Giant", "Test Drop", "Runeclaw Bear"]),
        Spec::default(),
    );
    let raider = perm(&d, "Test Raider");
    attack(&mut d, &[(raider, P1)]);
    d.pass_until(|g| g.stack_len() == 0 && g.battlefield_len() == 4 && settled(g));
    let state = |d: &Driver, n: &str| {
        let v = d.game.view(Audience::Omniscient);
        let o = v.battlefield.iter().find(|o| o.id == perm(d, n)).unwrap();
        (o.tapped, o.attacking)
    };
    assert_eq!(state(&d, "Test Giant"), (true, true));
    let mut d = two(&src, side(vec!["Test Horn"], vec!["Test Drop", "Runeclaw Bear"]), Spec::default());
    cast(&mut d, P0, "Test Drop", &[]);
    assert_eq!(state(&d, "Runeclaw Bear"), (true, false));
}

/// Put onto the battlefield attacking already: nothing more is asked. Under a player who isn't
/// attacking, it enters, and isn't an attacking creature.
/// CR: 508.4, 506.3b
#[test]
fn enters_attacking_already_or_under_another_player() {
    let src = RAIDER.replace(
        "(cards-in you hand creature) :to battlefield",
        "(cards-in you hand creature) :to battlefield :attacking",
    );
    let mut d =
        many(&src, vec![side(vec!["Test Horn", "Test Raider"], vec!["Test Giant"]), Spec::default(), Spec::default()]);
    let raider = perm(&d, "Test Raider");
    attack(&mut d, &[(raider, P1)]);
    d.pass_until(|g| g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Attacking { .. })));
    d.answer(Response::Target(TargetChoice::Player(P1)));
    d.pass_until(settled);
    assert!(named(&d, "Test Giant").is_some(), "asked once");
    let src = RAIDER.to_string() + &instant("Drop", "(move (cards-in you hand creature) :to battlefield)");
    let mut d = many(
        &src,
        vec![
            side(vec!["Test Raider"], vec![]),
            side(vec!["Test Horn"], vec!["Test Drop", "Test Giant"]),
            Spec::default(),
        ],
    );
    let raider = perm(&d, "Test Raider");
    attack(&mut d, &[(raider, P2)]);
    cast(&mut d, P1, "Test Drop", &[]);
    let v = d.game.view(Audience::Omniscient);
    assert!(!v.battlefield.iter().find(|o| o.id == perm(&d, "Test Giant")).unwrap().attacking);
}

/// "If an effect causes you to discard a card" doesn't see a discard that pays a cost, nor one for
/// hand size; "whenever you discard a card" sees them all.
/// CR: 701.9a, 601.2h, 514.1
#[test]
fn discarded_by_an_effect_only() {
    let src = r#"(card "Test Leng" (cost {0}) (types artifact)
  (static (replace (discarded _ (owned-by you) :effect) (modify (to library))))
  (triggered (discarded _ (owned-by you)) (gain-life you 1))
  (triggered (discarded _ (owned-by you) :effect) (gain-life you 10)))
(card "Test Altar" (cost {0}) (types artifact)
  (activated (cost (discard _ (cards-in you hand creature))) (gain-life you 100)))"#
        .to_string()
        + &instant("Mind", "(discard (cards-in you hand creature))");
    let mut d = two(
        &src,
        side(vec!["Test Leng", "Test Altar"], vec!["Runeclaw Bear", "Elite Vanguard", "Test Mind"]),
        Spec::default(),
    );
    let altar = perm(&d, "Test Altar");
    let bear = d.find(P0, "Runeclaw Bear", false);
    d.activate(altar);
    d.pay(vec![Response::Object(bear)]);
    d.pass_until(settled);
    assert!(in_graveyard(&d, P0, "Runeclaw Bear").is_some(), "a cost");
    assert_eq!(d.game.life(P0), 121);
    let library = d.game.view(Audience::Omniscient).players[0].library;
    cast(&mut d, P0, "Test Mind", &[]);
    assert!(in_graveyard(&d, P0, "Elite Vanguard").is_none());
    assert_eq!(d.game.view(Audience::Omniscient).players[0].library, library + 1, "an effect");
    assert_eq!(d.game.life(P0), 132);
}

/// "Dies" is said of any permanent put into a graveyard from the battlefield.
/// CR: 700.4
#[test]
fn dies_of_a_noncreature() {
    let src = r#"(card "Test Relic" (cost {0}) (types artifact) (triggered (dies _ (is this)) (gain-life you 1)))
(card "Test Watcher" (cost {0}) (types enchantment)
  (triggered (dies _ creature) (gain-life you 100))
  (triggered (dies _ any) (gain-life you 10)))"#
        .to_string()
        + &instant("Shatter", "(destroy (permanents artifact))");
    let mut d = two(&src, side(vec!["Test Relic", "Test Watcher"], vec!["Test Shatter"]), Spec::default());
    cast(&mut d, P0, "Test Shatter", &[]);
    assert_eq!(d.game.life(P0), 31);
}

/// Protection from red against a red source that has left.
/// CR: 702.16e, 113.7a, 608.2h
#[test]
fn protection_from_a_source_that_left() {
    let src = r#"(card "Test Bomb" (cost {0}) (types creature) (colors red) (pt 1 1)
  (activated (cost (sacrifice _ (permanents (is this)))) (for-each c (permanents creature) (damage this 2 c))))
(card "Test Knight" (cost {0}) (types creature) (pt 1 9) (static (affect this (protection (color red)))))
(card "Test Grey" (cost {0}) (types creature) (pt 1 9))"#;
    let mut d = two(src, side(vec!["Test Bomb", "Test Grey", "Test Knight"], vec![]), Spec::default());
    let b = perm(&d, "Test Bomb");
    activate(&mut d, P0, b, &[]);
    let damage = |n: &str| {
        let v = d.game.view(Audience::Omniscient);
        v.battlefield.iter().find(|o| o.id == perm(&d, n)).unwrap().damage
    };
    assert_eq!((damage("Test Grey"), damage("Test Knight")), (2, 0));
}

/// A shield against two sources: how much of each is prevented, the whole shield used.
/// CR: 615.7
#[test]
fn a_shield_divided_among_two_sources() {
    let src = r#"(card "Test Vampire" (cost {0}) (types creature) (pt 2 2) (keyword lifelink))
(card "Test Brute" (cost {0}) (types creature) (pt 2 2))"#
        .to_string()
        + &instant("Shield", "(effect (:next-time :this-turn) (prevent (dealt-damage :to-player (_ you)) :amount 3))")
        + &instant("Sting", "(together (for-each q (opponents) (for-each c (permanents creature) (damage c 2 q))))");
    for (n, gained) in [(1, 1), (2, 0)] {
        let mut d =
            two(&src, side(vec!["Test Vampire", "Test Brute"], vec!["Test Sting"]), side(vec![], vec!["Test Shield"]));
        cast(&mut d, P1, "Test Shield", &[]);
        cast_and_pass(&mut d, P0, "Test Sting", &[]);
        let vampire = perm(&d, "Test Vampire");
        let DecisionKind::ChooseNumber { reason: Reason::Prevent { source, .. }, min, max } = d.pending() else {
            panic!("{:?}", d.pending())
        };
        assert_eq!((min, max), (1, 2), "at least 1 of these 2: the other 2 can't use up the shield");
        let n = if source == vampire { n } else { 3 - n };
        d.answer(Response::Number(n));
        d.pass_until(settled);
        assert_eq!(d.game.life(P1), 19);
        assert_eq!(d.game.life(P0), 20 + gained);
    }
}

/// A delayed ability that triggers once, for the event its controller chose.
/// CR: 603.7b
#[test]
fn delayed_once_for_the_chosen_event() {
    for (which, life) in [("Runeclaw Bear", 22), ("Test Giant", 25)] {
        let src = r#"(card "Test Giant" (cost {0}) (types creature) (pt 5 5))"#.to_string()
            + &instant("Omen", "(delayed (dies x any) :once (gain-life you (power x)))")
            + &wrath();
        let mut d =
            two(&src, side(vec!["Runeclaw Bear", "Test Giant"], vec!["Test Omen", "Test Wrath"]), Spec::default());
        let id = perm(&d, which);
        cast(&mut d, P0, "Test Omen", &[]);
        cast_and_pass(&mut d, P0, "Test Wrath", &[]);
        let DecisionKind::ChooseNumber { reason: Reason::TriggerEvent { objects }, .. } = d.pending() else {
            panic!("{:?}", d.pending())
        };
        d.answer(Response::Number(objects.iter().position(|&o| o == id).unwrap() as u32));
        d.pass_until(settled);
        assert_eq!(d.game.life(P0), life);
    }
}

/// `(this-game PATTERN)`: this game's events, earlier turns included ("you've cast another spell
/// named … this game", Approach of the Second Sun): the second cast, two turns later, counts the first.
/// CR: 608.2c
#[test]
fn this_game_counts_earlier_turns() {
    let src = instant("Sun", "(if (>= (this-game (casts _ (and instant (not (is this))) :by you)) 1) (win-game you))");
    // (A library of Suns: one is in hand on turn 3 whatever the cleanup discarded.)
    let suns = Spec { library: Some(vec!["Test Sun"; 20]), ..Spec::default() };
    let mut d = two(&src, suns, side(vec![], vec![]));
    cast(&mut d, P0, "Test Sun", &[]);
    assert!(d.game.outcome().is_none(), "the first cast: no other one yet");
    to_main(&mut d, 3, P0);
    cast(&mut d, P0, "Test Sun", &[]);
    assert_eq!(format!("{:?}", d.game.outcome()), format!("{:?}", Some(Outcome::Win(P0))));
}

/// `(may-cast :from graveyard :once)`: one spell; casting one ends it, another permission gives
/// another (Chainer, Nightmare Adept's rulings).
/// CR: 601.3, 611.2c
#[test]
fn a_one_spell_permission_is_used_up() {
    let src = "(card \"Test Chain\" (cost {0}) (types artifact) (activated (cost) \
        (effect :end-of-turn (affect (cards-in you graveyard creature) (may-cast :from graveyard :once)))))\n\
        (card \"Test Bear\" (cost {0}) (types creature) (pt 2 2))";
    let me = Spec { battlefield: vec!["Test Chain"], graveyard: vec!["Test Bear", "Test Bear"], ..Spec::default() };
    let mut d = two(src, me, side(vec![], vec![]));
    let chain = perm(&d, "Test Chain");
    let bears = |d: &Driver| -> Vec<ObjectId> {
        d.game.view(Audience::Omniscient).players[0]
            .graveyard
            .iter()
            .filter(|o| d.game.chars(o.id).is_some_and(|c| c.name == "Test Bear"))
            .map(|o| o.id)
            .collect()
    };
    let castable = |d: &Driver| bears(d).iter().filter(|&&b| legal(d).contains(&Response::Cast(b))).count();
    assert_eq!(castable(&d), 0);
    activate(&mut d, P0, chain, &[]);
    assert_eq!(castable(&d), 2, "either may be cast");
    let first = bears(&d)[0];
    d.answer(Response::Cast(first));
    d.pay(vec![]);
    d.pass_until(settled);
    assert_eq!(castable(&d), 0, "the permission is used up");
    activate(&mut d, P0, chain, &[]);
    assert_eq!(castable(&d), 1, "another permission, another spell");
}
