//! Form tests (family 5): the statements that choose and control the flow, the cost parts, the
//! card fields and the prelude's keywords, each in a situation that would show a wrong meaning:
//! a permanent that changed controller, a lost ability, a copy, a spell that doesn't resolve, an
//! alternative cost from another zone, several players.

use tcg_harness::{Driver, P0, P1, P2, Spec, scenario_with, scenario_with_n};
use tcg_kernel::*;

fn cards(src: &str) -> Vec<tcg_ir::CardDef> {
    let prelude = tcg_lang::load_prelude(&std::fs::read_to_string("../../cards/prelude.card").unwrap()).unwrap();
    tcg_lang::compile_source(&format!("{COMMON}\n{src}"), &prelude).unwrap()
}

/// Cards several tests use.
const COMMON: &str = r#"
(card "Test Bear" (cost {0}) (types creature) (subtypes bear) (pt 2 2))
(card "Test Steal" (cost {0}) (types instant)
  (spell (target t (permanents)) (effect :forever (affect t (control you)))))
(card "Test Kill" (cost {0}) (types instant) (spell (target t (permanents)) (destroy t)))
(card "Test Blank" (cost {0}) (types enchantment)
  (static (affect (permanents creature) (lose-all-abilities))))
(card "Test Twin" (cost {0}) (types instant) (spell (target s (spells)) (copy-spell s)))
(card "Test Flicker" (cost {0}) (types instant)
  (spell (target t (permanents)) (as e (exile t)) (move e :to battlefield)))
(card "Test Hush" (cost {0}) (types enchantment)
  (static (affect (objects graveyard) (lose-all-abilities))))
"#;

fn legal(d: &Driver) -> Vec<Response> {
    let mut out = Vec::new();
    d.game.legal(&mut out);
    out
}

fn name_of(d: &Driver, o: &ObjectView) -> String {
    o.card.and_then(|c| d.game.db().get(c)).map(|c| c.name.clone()).unwrap_or_default()
}

/// The permanents whose name is `name` now.
fn on_bf(d: &Driver, name: &str) -> Vec<ObjectId> {
    d.game.battlefield().iter().copied().filter(|&o| d.game.chars(o).is_some_and(|c| c.name == name)).collect()
}

fn named(d: &Driver, name: &str) -> Option<ObjectId> {
    on_bf(d, name).first().copied()
}

fn the(d: &Driver, name: &str) -> ObjectId {
    named(d, name).unwrap_or_else(|| panic!("no {name} on the battlefield"))
}

fn view(d: &Driver) -> View {
    d.game.view(Audience::Omniscient)
}

/// The cards named `name` in the zone of `p`.
fn in_zone(d: &Driver, p: PlayerId, zone: &str, name: &str) -> Vec<ObjectId> {
    let v = view(d);
    let l = match zone {
        "hand" => v.players[p.0 as usize].hand.clone(),
        "graveyard" => v.players[p.0 as usize].graveyard.clone(),
        "exile" => v.exile.clone(),
        "stack" => v.stack.clone(),
        "command" => v.command.clone(),
        "battlefield" => v.battlefield.iter().filter(|o| o.controller == p).cloned().collect(),
        z => panic!("{z}"),
    };
    l.iter().filter(|o| name_of(d, o) == name).map(|o| o.id).collect()
}

fn hand(d: &Driver, p: PlayerId) -> usize {
    view(d).players[p.0 as usize].hand.len()
}

fn counters(d: &Driver, o: ObjectId, kind: &str) -> u32 {
    let v = view(d);
    v.battlefield
        .iter()
        .chain(&v.exile)
        .filter(|x| x.id == o)
        .flat_map(|x| x.counters.clone())
        .filter(|c| c.0 == kind)
        .map(|c| c.1)
        .sum()
}

fn is_tapped(d: &Driver, o: ObjectId) -> bool {
    view(d).battlefield.iter().any(|x| x.id == o && x.tapped)
}

/// How many Forests are tapped: the mana spent.
fn spent(d: &Driver) -> usize {
    on_bf(d, "Forest").iter().filter(|&&f| is_tapped(d, f)).count()
}

/// Nothing on the stack and a player has priority (no choice of a resolution is pending).
fn settled(g: &Game) -> bool {
    g.stack_len() == 0 && at_priority(g)
}

fn at_priority(g: &Game) -> bool {
    g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Priority))
}

fn priority_of(g: &Game, p: PlayerId) -> bool {
    at_priority(g) && g.pending().is_some_and(|x| x.decider == p)
}

/// How a test's players answer what it doesn't ask itself.
#[derive(Clone, Default)]
struct Ans {
    yes: bool,
    /// 601.2b: the way to cast (0: its mana cost, when possible).
    alt: u32,
    /// Optional additional costs and kicker.
    opt: u32,
    /// X, modes and effect's numbers.
    n: u32,
    /// Answers taken whenever they're legal, the first first.
    prefer: Vec<Response>,
}

fn yes() -> Ans {
    Ans { yes: true, ..Ans::default() }
}

fn prefer(rs: &[Response]) -> Ans {
    Ans { yes: true, prefer: rs.to_vec(), ..Ans::default() }
}

fn obj(o: ObjectId) -> Response {
    Response::Object(o)
}

fn tgt(o: ObjectId) -> Response {
    Response::Target(TargetChoice::Object(o))
}

/// One answer to the pending decision.
fn step(d: &mut Driver, a: &Ans) {
    let l = legal(d);
    if let Some(r) = a.prefer.iter().find(|r| l.contains(r)) {
        return d.answer(r.clone());
    }
    let r = match d.pending() {
        DecisionKind::Priority => Response::Pass,
        DecisionKind::Declare(_) if l.contains(&Response::Done) => Response::Done,
        DecisionKind::YesNo { .. } => Response::Bool(a.yes),
        DecisionKind::ChooseNumber { reason, min, max } => Response::Number(match reason {
            Reason::CastingCost => a.alt.min(max),
            Reason::Kicker | Reason::OptionalCost(_) => a.opt,
            Reason::ChooseX | Reason::Mode | Reason::Effect => a.n.clamp(min, max),
            _ => min,
        }),
        DecisionKind::ManaAbilities => {
            let owed = d.game.paying().map_or(0, |(g, c)| g + c.iter().sum::<u32>());
            let pool: u32 = d.game.pool(d.decider()).iter().sum();
            let m = l.iter().find(|r| matches!(r, Response::ActivateMana { .. })).cloned();
            m.filter(|_| pool < owed).unwrap_or(Response::Done)
        }
        DecisionKind::Pay { .. } => l
            .iter()
            .find(|r| matches!(r, Response::PayPart(_)))
            .or_else(|| l.iter().find(|r| matches!(r, Response::Spend(_))))
            .cloned()
            .unwrap_or(Response::Cancel),
        _ => l[0].clone(),
    };
    d.answer(r);
}

/// Answer with `a` until `stop` holds.
fn run(d: &mut Driver, a: &Ans, mut stop: impl FnMut(&Game) -> bool) {
    for _ in 0..5_000 {
        if d.game.pending().is_none() || stop(&d.game) {
            return;
        }
        step(d, a);
    }
    panic!("run never stopped at {:?}", d.game.pending());
}

/// Answer `r`, then finish the announcement: the next priority.
fn announce(d: &mut Driver, r: Response, a: &Ans) {
    let l = legal(d);
    assert!(l.contains(&r), "{r:?} isn't legal: {l:?}");
    d.answer(r);
    run(d, a, at_priority);
}

/// Cast a card of P's hand (P has priority), and let the stack resolve.
fn cast(d: &mut Driver, p: PlayerId, name: &str, a: &Ans) {
    put(d, p, name, a);
    run(d, a, settled);
}

/// Cast a card of P's hand, left on the stack.
fn put(d: &mut Driver, p: PlayerId, name: &str, a: &Ans) {
    let o = in_zone(d, p, "hand", name)[0];
    announce(d, Response::Cast(o), a);
}

/// Cast a spell with one object target and resolve only it.
fn cast_over(d: &mut Driver, p: PlayerId, name: &str, on: ObjectId) {
    let n = d.game.stack_len();
    put(d, p, name, &prefer(&[tgt(on)]));
    run(d, &yes(), |g| g.stack_len() == n && at_priority(g));
}

fn offered(d: &Driver, source: ObjectId) -> Option<Response> {
    legal(d).into_iter().find(|r| matches!(r, Response::Activate { source: s, .. } if *s == source))
}

fn activate(d: &mut Driver, source: ObjectId, a: &Ans) {
    let r = offered(d, source).expect("can be activated");
    announce(d, r, a);
}

/// Pass until `p` has priority with an empty stack in this player's precombat main phase.
fn to_main(d: &mut Driver, p: PlayerId) {
    run(d, &Ans::default(), |g| {
        g.active_player() == p && g.step() == Some(Step::PrecombatMain) && settled(g) && priority_of(g, p)
    });
}

/// Pass until `p` has priority with something on the stack.
fn respond_as(d: &mut Driver, p: PlayerId) {
    run(d, &yes(), |g| g.stack_len() > 0 && priority_of(g, p));
}

fn next_turn(d: &mut Driver, a: &Ans) {
    let t = d.game.turn_number();
    run(d, a, |g| g.turn_number() > t);
}

fn pt(d: &Driver, o: ObjectId) -> (i32, i32) {
    let c = d.game.chars(o).unwrap();
    (c.power.unwrap(), c.toughness.unwrap())
}

/// Close a declaration, if it's still open.
fn done(d: &mut Driver) {
    if matches!(d.pending(), DecisionKind::Declare(_)) {
        d.answer(Response::Done);
    }
}

fn to_attack(d: &mut Driver) {
    run(d, &yes(), |g| g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Declare(DeclareKind::Attackers))));
}

// ---------------------------------------------------------------------------------------------
// Keywords: alternative costs

const EVOKER: &str = r#"(card "Test Evoker" (cost {4}) (types creature) (pt 2 2) (keyword evoke {0}))"#;

/// Evoke: "its controller sacrifices it": whoever controls the permanent as the trigger
/// resolves, not the player the trigger belongs to.
/// CR: 702.74a, 701.21a
#[test]
fn evoke_sacrificed_by_its_new_controller() {
    let mut d = scenario_with(
        cards(EVOKER),
        Spec { hand: vec!["Test Evoker"], ..Spec::default() },
        Spec { hand: vec!["Test Steal"], ..Spec::default() },
    );
    put(&mut d, P0, "Test Evoker", &Ans { alt: 1, ..yes() });
    run(&mut d, &yes(), |g| g.battlefield_len() > 0 && g.stack_len() == 1 && priority_of(g, P1));
    let e = the(&d, "Test Evoker");
    cast_over(&mut d, P1, "Test Steal", e);
    run(&mut d, &yes(), settled);
    assert!(named(&d, "Test Evoker").is_none(), "P1, its controller, sacrificed it");
    assert_eq!(in_zone(&d, P0, "graveyard", "Test Evoker").len(), 1);
}

/// An evoked permanent that was blinked with the trigger on the stack is a new object: it stays.
/// CR: 702.74a, 400.7
#[test]
fn evoked_then_blinked_stays() {
    let mut d = scenario_with(
        cards(EVOKER),
        Spec { hand: vec!["Test Evoker", "Test Flicker"], ..Spec::default() },
        Spec::default(),
    );
    put(&mut d, P0, "Test Evoker", &Ans { alt: 1, ..yes() });
    run(&mut d, &yes(), |g| g.battlefield_len() > 0 && g.stack_len() == 1 && priority_of(g, P0));
    let e = the(&d, "Test Evoker");
    cast_over(&mut d, P0, "Test Flicker", e);
    run(&mut d, &yes(), settled);
    assert!(named(&d, "Test Evoker").is_some());
}

/// The evoke cost may be paid by whoever may cast the card, from whatever zone: another player's
/// card in exile. It is then sacrificed and goes to its owner's graveyard.
/// CR: 702.74a, 118.9, 601.2b
#[test]
fn evoke_another_players_card_from_exile() {
    let src = format!(
        r#"{EVOKER}
(card "Test Borrow" (cost {{0}}) (types sorcery)
  (spell (target t (objects graveyard)) (as e (exile t)) (effect :end-of-turn (affect e (may-play)))))"#
    );
    let mut d = scenario_with(
        cards(&src),
        Spec { hand: vec!["Test Borrow"], ..Spec::default() },
        Spec { graveyard: vec!["Test Evoker"], ..Spec::default() },
    );
    cast(&mut d, P0, "Test Borrow", &yes());
    let card = in_zone(&d, P0, "exile", "Test Evoker")[0];
    announce(&mut d, Response::Cast(card), &Ans { alt: 1, ..yes() });
    run(&mut d, &yes(), settled);
    assert!(named(&d, "Test Evoker").is_none());
    assert_eq!(in_zone(&d, P1, "graveyard", "Test Evoker").len(), 1);
}

/// Evoke from the command zone: the alternative cost is offered there too, and the commander tax
/// is added to it.
/// CR: 702.74a, 903.8, 118.9d
#[test]
fn evoke_a_commander() {
    let src = r#"(card "Test Chief" (cost {5}) (supertypes legendary) (types creature) (pt 2 2) (keyword evoke {0}))"#;
    let mut d = scenario_with_n(
        cards(src),
        vec![
            Spec { battlefield: vec!["Forest"; 2], commanders: vec!["Test Chief"], ..Spec::default() },
            Spec { commanders: vec!["Test Chief"], ..Spec::default() },
        ],
        Options {
            commander: Some(CommanderOptions { check_decks: false, ..CommanderOptions::default() }),
            ..Options::default()
        },
    );
    for tapped in [0, 2] {
        let c = in_zone(&d, P0, "command", "Test Chief");
        let c = *c.iter().find(|&&o| legal(&d).contains(&Response::Cast(o))).expect("castable");
        announce(&mut d, Response::Cast(c), &Ans { alt: 1, ..yes() });
        run(&mut d, &yes(), settled);
        assert!(named(&d, "Test Chief").is_none(), "evoked");
        assert_eq!(spent(&d), tapped, "the tax");
    }
}

const DASHER: &str = r#"(card "Test Dasher" (cost {4}) (types creature) (pt 2 2) (keyword dash {0}))"#;

/// "If this spell's dash cost was paid, return the permanent … to its owner's hand" functions on
/// the stack: an effect that takes away creatures' abilities doesn't stop it; haste, an ability
/// of the permanent, is lost.
/// CR: 702.109a
#[test]
fn dash_without_abilities_still_returns() {
    let mut d = scenario_with(
        cards(DASHER),
        Spec { hand: vec!["Test Dasher"], ..Spec::default() },
        Spec { battlefield: vec!["Test Blank"], ..Spec::default() },
    );
    cast(&mut d, P0, "Test Dasher", &Ans { alt: 1, ..yes() });
    let o = the(&d, "Test Dasher");
    assert!(!d.game.chars(o).unwrap().has("haste"));
    next_turn(&mut d, &yes());
    assert!(named(&d, "Test Dasher").is_none(), "returned at the end step");
}

/// Blitz's "sacrifice the permanent this spell becomes" functions on the stack too.
/// CR: 702.152a
#[test]
fn blitz_without_abilities_still_sacrificed() {
    let src = r#"(card "Test Blitzer" (cost {4}) (types creature) (pt 2 2) (keyword blitz (cost {0})))"#;
    let mut d = scenario_with(
        cards(src),
        Spec { hand: vec!["Test Blitzer"], ..Spec::default() },
        Spec { battlefield: vec!["Test Blank"], ..Spec::default() },
    );
    cast(&mut d, P0, "Test Blitzer", &Ans { alt: 1, ..yes() });
    next_turn(&mut d, &yes());
    assert!(named(&d, "Test Blitzer").is_none());
}

/// A copy of a dashed spell is dashed (707.10): the token has haste and leaves at the end step.
/// CR: 702.109a, 707.10, 608.3f
#[test]
fn copy_of_a_dashed_spell() {
    let mut d = scenario_with(
        cards(DASHER),
        Spec { hand: vec!["Test Dasher", "Test Twin"], ..Spec::default() },
        Spec::default(),
    );
    put(&mut d, P0, "Test Dasher", &Ans { alt: 1, ..yes() });
    cast(&mut d, P0, "Test Twin", &yes());
    let both = on_bf(&d, "Test Dasher");
    assert_eq!(both.len(), 2);
    for &o in &both {
        assert!(d.game.chars(o).unwrap().has("haste"), "dashed");
    }
    next_turn(&mut d, &yes());
    assert!(named(&d, "Test Dasher").is_none(), "both returned");
    assert_eq!(in_zone(&d, P0, "hand", "Test Dasher").len(), 1);
}

/// A dashed creature another player controls at the end step still returns to its owner's hand.
/// CR: 702.109a
#[test]
fn dashed_then_stolen() {
    let mut d = scenario_with(
        cards(DASHER),
        Spec { hand: vec!["Test Dasher"], ..Spec::default() },
        Spec { hand: vec!["Test Steal"], ..Spec::default() },
    );
    cast(&mut d, P0, "Test Dasher", &Ans { alt: 1, ..yes() });
    let o = the(&d, "Test Dasher");
    run(&mut d, &yes(), |g| priority_of(g, P1));
    cast(&mut d, P1, "Test Steal", &prefer(&[tgt(o)]));
    next_turn(&mut d, &yes());
    assert!(named(&d, "Test Dasher").is_none());
    assert_eq!(in_zone(&d, P0, "hand", "Test Dasher").len(), 1);
}

// ---------------------------------------------------------------------------------------------
// Keywords: cascade, buyback, rebound, offspring

const CASCADER: &str = r#"(card "Test Cascader" (cost {3}) (types creature) (pt 3 3) (keyword cascade))"#;

/// Cascade casts only if the resulting spell's mana value is less than the cascade spell's: the
/// Adventure (mana value 6) of a card with mana value 1 isn't offered.
/// CR: 702.85a, 716.2
#[test]
fn cascade_not_into_a_bigger_adventure() {
    let src = format!(
        r#"{CASCADER}
(card "Test Sage" (cost {{1}}) (types creature) (pt 1 1)
  (adventure "Test Boon" (cost {{6}}) (types sorcery) (spell (gain-life you 10))))"#
    );
    let mut d = scenario_with(
        cards(&src),
        Spec {
            battlefield: vec!["Forest"; 3],
            hand: vec!["Test Cascader"],
            library: Some(vec!["Test Sage"; 20]),
            ..Spec::default()
        },
        Spec::default(),
    );
    cast(&mut d, P0, "Test Cascader", &Ans { alt: 1, ..yes() });
    assert_eq!(d.game.life(P0), 20, "not cast as the Adventure");
    assert!(named(&d, "Test Sage").is_some(), "cast as the creature");
}

/// The same for the back face of a modal double-faced card: front face mana value 1, back 6.
/// CR: 702.85a, 712.8b
#[test]
fn cascade_not_into_a_bigger_back_face() {
    let src = format!(
        r#"{CASCADER}
(card "Test Front" (cost {{1}}) (types creature) (pt 1 1) (layout modal-dfc)
  (back-face "Test Back" (cost {{6}}) (types sorcery) (spell (gain-life you 10))))"#
    );
    let mut d = scenario_with(
        cards(&src),
        Spec {
            battlefield: vec!["Forest"; 3],
            hand: vec!["Test Cascader"],
            library: Some(vec!["Test Front"; 20]),
            ..Spec::default()
        },
        Spec::default(),
    );
    cast(&mut d, P0, "Test Cascader", &Ans { alt: 1, ..yes() });
    assert_eq!(d.game.life(P0), 20, "not cast as the back face");
    assert!(named(&d, "Test Front").is_some());
}

/// Cascade still happens if the spell is countered before the trigger resolves; its mana value is
/// then the one it last had.
/// CR: 702.85a, 608.2h
#[test]
fn cascade_of_a_countered_spell() {
    let src = format!(
        r#"{CASCADER}
(card "Test No" (cost {{0}}) (types instant) (spell (target s (spells)) (counter s)))"#
    );
    let mut d = scenario_with(
        cards(&src),
        Spec {
            battlefield: vec!["Forest"; 3],
            hand: vec!["Test Cascader"],
            library: Some(vec!["Test Bear"; 20]),
            ..Spec::default()
        },
        Spec { hand: vec!["Test No"], ..Spec::default() },
    );
    put(&mut d, P0, "Test Cascader", &yes());
    let s = in_zone(&d, P0, "stack", "Test Cascader")[0];
    respond_as(&mut d, P1);
    cast_over(&mut d, P1, "Test No", s);
    run(&mut d, &yes(), settled);
    assert!(named(&d, "Test Cascader").is_none());
    assert!(named(&d, "Test Bear").is_some(), "cascaded");
}

const BUYBACKER: &str = r#"(card "Test Buyback" (cost {0}) (types instant) (keyword buyback (cost {0})) (keyword rebound)
  (spell (target t (permanents creature)) (put-counters t +1/+1 1)))
(card "Test Again" (cost {0}) (types instant) (keyword buyback (cost {0}))
  (spell (target t (permanents creature)) (put-counters t +1/+1 1)))
(card "Test Rebound" (cost {0}) (types instant) (keyword rebound)
  (spell (target t (permanents creature)) (put-counters t +1/+1 1)))"#;

/// A buyback spell, or one with rebound, whose only target is illegal doesn't resolve: it goes to
/// the graveyard.
/// CR: 608.2b, 702.27a, 702.88a
#[test]
fn buyback_and_rebound_that_dont_resolve() {
    for name in ["Test Again", "Test Rebound"] {
        let mut d = scenario_with(
            cards(BUYBACKER),
            Spec { battlefield: vec!["Test Bear"], hand: vec![name], ..Spec::default() },
            Spec { hand: vec!["Test Kill"], ..Spec::default() },
        );
        let bear = the(&d, "Test Bear");
        put(&mut d, P0, name, &Ans { opt: 1, ..yes() });
        respond_as(&mut d, P1);
        cast_over(&mut d, P1, "Test Kill", bear);
        run(&mut d, &yes(), settled);
        assert_eq!(in_zone(&d, P0, "graveyard", name).len(), 1, "{name}");
    }
}

/// Buyback and rebound on one spell: both replace its move to the graveyard, its controller
/// chooses one.
/// CR: 616.1, 702.27a, 702.88a
#[test]
fn buyback_or_rebound_is_a_choice() {
    let mut d = scenario_with(
        cards(BUYBACKER),
        Spec { battlefield: vec!["Test Bear"], hand: vec!["Test Buyback"], ..Spec::default() },
        Spec::default(),
    );
    put(&mut d, P0, "Test Buyback", &Ans { opt: 1, ..yes() });
    run(&mut d, &yes(), |g| {
        settled(g)
            || g.pending().is_some_and(|p| {
                matches!(p.kind, DecisionKind::ChooseNumber { reason: Reason::Replacement { .. }, .. })
            })
    });
    let DecisionKind::ChooseNumber { max, .. } = d.pending() else { panic!("a choice, not {:?}", d.pending()) };
    assert_eq!(max, 1, "two effects");
    run(&mut d, &yes(), settled);
    let n = in_zone(&d, P0, "hand", "Test Buyback").len() + in_zone(&d, P0, "exile", "Test Buyback").len();
    assert_eq!(n, 1);
}

/// Flashback with the buyback cost paid too: "exile this card instead of putting it anywhere
/// else" wins whichever replacement is applied first.
/// CR: 702.34a, 702.27a, 616.1
#[test]
fn flashback_with_buyback_is_exiled() {
    let src = r#"(card "Test Both" (cost {0}) (types sorcery) (keyword flashback {0}) (keyword buyback (cost {0}))
  (spell (gain-life you 1)))"#;
    for pick in 0..2 {
        let mut d =
            scenario_with(cards(src), Spec { graveyard: vec!["Test Both"], ..Spec::default() }, Spec::default());
        let c = in_zone(&d, P0, "graveyard", "Test Both")[0];
        announce(&mut d, Response::Cast(c), &Ans { opt: 1, ..yes() });
        run(&mut d, &Ans { prefer: vec![Response::Number(pick)], ..yes() }, settled);
        assert_eq!(d.game.life(P0), 21);
        assert_eq!(in_zone(&d, P0, "exile", "Test Both").len(), 1, "order {pick}");
    }
}

/// A spell cast with rebound from exile wasn't cast from a hand: it doesn't rebound again.
/// CR: 702.88a
#[test]
fn rebound_once() {
    let mut d = scenario_with(
        cards(BUYBACKER),
        Spec { battlefield: vec!["Test Bear"], hand: vec!["Test Rebound"], ..Spec::default() },
        Spec::default(),
    );
    let bear = the(&d, "Test Bear");
    cast(&mut d, P0, "Test Rebound", &yes());
    assert_eq!(in_zone(&d, P0, "exile", "Test Rebound").len(), 1);
    run(&mut d, &yes(), |g| g.turn_number() == 3 && g.step() == Some(Step::PrecombatMain));
    assert_eq!(counters(&d, bear, "+1/+1"), 2);
    assert_eq!(in_zone(&d, P0, "graveyard", "Test Rebound").len(), 1);
}

const PARENT: &str = r#"(card "Test Parent" (cost {0}) (types creature) (pt 3 3) (keyword offspring {0}))"#;

/// A copy of a creature spell whose offspring cost was paid: it was paid for the copy too.
/// CR: 702.175a, 707.10
#[test]
fn copy_of_an_offspring_spell() {
    let mut d = scenario_with(
        cards(PARENT),
        Spec { hand: vec!["Test Parent", "Test Twin"], ..Spec::default() },
        Spec::default(),
    );
    put(&mut d, P0, "Test Parent", &Ans { opt: 1, ..yes() });
    cast(&mut d, P0, "Test Twin", &yes());
    let mut p: Vec<i32> = on_bf(&d, "Test Parent").iter().map(|&o| pt(&d, o).0).collect();
    p.sort();
    assert_eq!(p, vec![1, 1, 3, 3]);
}

/// Offspring when the creature left before the trigger resolves: the token copies it as it last
/// existed.
/// CR: 702.175a, 608.2h
#[test]
fn offspring_of_a_dead_parent() {
    let mut d = scenario_with(
        cards(PARENT),
        Spec { hand: vec!["Test Parent", "Test Kill"], ..Spec::default() },
        Spec::default(),
    );
    put(&mut d, P0, "Test Parent", &Ans { opt: 1, ..yes() });
    run(&mut d, &yes(), |g| g.battlefield_len() > 0 && g.stack_len() == 1 && priority_of(g, P0));
    let o = the(&d, "Test Parent");
    cast_over(&mut d, P0, "Test Kill", o);
    run(&mut d, &yes(), settled);
    let all = on_bf(&d, "Test Parent");
    assert_eq!(all.len(), 1);
    assert_eq!(pt(&d, all[0]), (1, 1));
}

// ---------------------------------------------------------------------------------------------
// Keywords: dying and returning

const PERSISTER: &str = r#"(card "Test Persister" (cost {0}) (types creature) (pt 3 3) (keyword persist))
(card "Test Both Ways" (cost {0}) (types creature) (pt 3 3) (keyword persist) (keyword undying))"#;

/// Persist returns the card under its owner's control, though another player controlled it (and
/// the ability) as it died.
/// CR: 702.79a, 603.3a
#[test]
fn persist_under_its_owners_control() {
    let mut d = scenario_with(
        cards(PERSISTER),
        Spec { battlefield: vec!["Test Persister"], ..Spec::default() },
        Spec { hand: vec!["Test Steal", "Test Kill"], ..Spec::default() },
    );
    to_main(&mut d, P1);
    let o = the(&d, "Test Persister");
    cast(&mut d, P1, "Test Steal", &prefer(&[tgt(o)]));
    cast(&mut d, P1, "Test Kill", &prefer(&[tgt(o)]));
    let o = the(&d, "Test Persister");
    assert_eq!(d.game.chars(o).unwrap().controller, P0);
    assert_eq!(counters(&d, o, "-1/-1"), 1);
}

/// A creature that lost persist before it died doesn't return (it looks back, 603.10a); and the
/// card's absence from the graveyard stops the return.
/// CR: 702.79a, 603.10a, 400.7
#[test]
fn persist_lost_or_card_gone() {
    let src = format!(
        r#"{PERSISTER}
(card "Test Grave" (cost {{0}}) (types instant) (spell (exile (objects graveyard))))"#
    );
    let mut d = scenario_with(
        cards(&src),
        Spec { battlefield: vec!["Test Persister", "Test Blank"], hand: vec!["Test Kill"], ..Spec::default() },
        Spec::default(),
    );
    let o = the(&d, "Test Persister");
    cast(&mut d, P0, "Test Kill", &prefer(&[tgt(o)]));
    assert!(named(&d, "Test Persister").is_none(), "no persist");
    let mut d = scenario_with(
        cards(&src),
        Spec { battlefield: vec!["Test Persister"], hand: vec!["Test Kill", "Test Grave"], ..Spec::default() },
        Spec::default(),
    );
    let o = the(&d, "Test Persister");
    put(&mut d, P0, "Test Kill", &prefer(&[tgt(o)]));
    run(&mut d, &yes(), |g| g.battlefield_len() == 0 && priority_of(g, P0));
    assert_eq!(d.game.stack_len(), 1, "the trigger");
    cast(&mut d, P0, "Test Grave", &yes());
    assert!(named(&d, "Test Persister").is_none(), "exiled");
}

/// Persist and undying on one creature both trigger; the first to resolve returns it, the second
/// finds no card in the graveyard.
/// CR: 702.79a, 702.93a, 400.7
#[test]
fn persist_and_undying() {
    let mut d = scenario_with(
        cards(PERSISTER),
        Spec { battlefield: vec!["Test Both Ways"], hand: vec!["Test Kill"], ..Spec::default() },
        Spec::default(),
    );
    let o = the(&d, "Test Both Ways");
    cast(&mut d, P0, "Test Kill", &prefer(&[tgt(o)]));
    let o = the(&d, "Test Both Ways");
    assert_eq!(counters(&d, o, "-1/-1") + counters(&d, o, "+1/+1"), 1);
}

/// An unearthed creature blinked is a new object: it isn't exiled at the end step. (The exile of
/// the blink isn't "anywhere else": nothing hinders its return.)
/// CR: 702.84a, 400.7
#[test]
fn unearthed_then_blinked() {
    let src = r#"(card "Test Ghoul" (cost {9}) (types creature) (pt 3 3) (keyword unearth {0}))"#;
    let mut d = scenario_with(
        cards(src),
        Spec { graveyard: vec!["Test Ghoul"], hand: vec!["Test Flicker"], ..Spec::default() },
        Spec::default(),
    );
    let c = in_zone(&d, P0, "graveyard", "Test Ghoul")[0];
    activate(&mut d, c, &yes());
    run(&mut d, &yes(), settled);
    let o = the(&d, "Test Ghoul");
    assert!(d.game.chars(o).unwrap().has("haste"));
    cast(&mut d, P0, "Test Flicker", &prefer(&[tgt(o)]));
    let o = named(&d, "Test Ghoul").expect("returned by the blink");
    assert!(!d.game.chars(o).unwrap().has("haste"), "a new object");
    next_turn(&mut d, &yes());
    assert!(named(&d, "Test Ghoul").is_some());
}

/// Unearth: an unearthed creature that would be bounced is exiled; a graveyard card without
/// abilities can't be unearthed, escaped or flashed back.
/// CR: 702.84a, 702.138a, 702.34a, 113.6
#[test]
fn unearth_bounced_and_graveyard_abilities_lost() {
    let src = r#"(card "Test Ghoul" (cost {9}) (types creature) (pt 3 3) (keyword unearth {0}))
(card "Test Runner" (cost {0}) (types creature) (pt 3 3) (keyword escape (cost {0})))
(card "Test Recall" (cost {0}) (types instant) (keyword flashback {0}) (spell (gain-life you 1)))
(card "Test Bounce" (cost {0}) (types instant) (spell (target t (permanents)) (move t :to hand)))"#;
    let side = |hush: bool| Spec {
        graveyard: vec!["Test Ghoul", "Test Runner", "Test Recall"],
        hand: vec!["Test Bounce"],
        battlefield: if hush { vec!["Test Hush"] } else { vec![] },
        ..Spec::default()
    };
    let mut d = scenario_with(cards(src), side(false), Spec::default());
    let c = in_zone(&d, P0, "graveyard", "Test Ghoul")[0];
    for n in ["Test Runner", "Test Recall"] {
        assert!(legal(&d).contains(&Response::Cast(in_zone(&d, P0, "graveyard", n)[0])), "{n}");
    }
    activate(&mut d, c, &yes());
    run(&mut d, &yes(), settled);
    let o = the(&d, "Test Ghoul");
    cast(&mut d, P0, "Test Bounce", &prefer(&[tgt(o)]));
    assert_eq!(in_zone(&d, P0, "exile", "Test Ghoul").len(), 1);
    let d = scenario_with(cards(src), side(true), Spec::default());
    assert!(offered(&d, in_zone(&d, P0, "graveyard", "Test Ghoul")[0]).is_none());
    for n in ["Test Runner", "Test Recall"] {
        assert!(!legal(&d).contains(&Response::Cast(in_zone(&d, P0, "graveyard", n)[0])), "{n}");
    }
}

// ---------------------------------------------------------------------------------------------
// Keywords: hand, exile

const SPECIAL: &str = r#"
(card "Test Seer" (cost {9}) (types instant) (keyword foretell (cost {0})) (spell (gain-life you 1)))
(card "Test Plotter" (cost {9}) (types instant) (keyword plot (cost {0})) (spell (gain-life you 1)))
(card "Test Sleeper" (cost {9}) (types instant) (keyword suspend 2 (cost {0})) (spell (gain-life you 1)))
(card "Test Split" (cost {0}) (types instant) (keyword split-second) (spell (gain-life you 1)))
(card "Test Cheaper" (cost {0}) (types enchantment) (static (ability-cost-reduction any 2)))"#;

/// Foretell is a special action: split second doesn't stop it; plot needs an empty stack; suspend
/// needs the card to be castable now, which split second forbids.
/// CR: 702.143b, 702.61b, 702.170a, 702.62c, 116.2
#[test]
fn special_actions_under_split_second() {
    let mut d = scenario_with(
        cards(SPECIAL),
        Spec {
            battlefield: vec!["Forest", "Forest"],
            hand: vec!["Test Seer", "Test Plotter", "Test Sleeper", "Test Split"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let card = |d: &Driver, n: &str| in_zone(d, P0, "hand", n)[0];
    for n in ["Test Seer", "Test Plotter", "Test Sleeper"] {
        assert!(offered(&d, card(&d, n)).is_some(), "{n}");
    }
    put(&mut d, P0, "Test Split", &yes());
    assert!(offered(&d, card(&d, "Test Plotter")).is_none(), "the stack isn't empty");
    assert!(offered(&d, card(&d, "Test Sleeper")).is_none(), "can't be cast now");
    assert!(offered(&d, card(&d, "Test Seer")).is_some(), "a special action");
}

/// The cost of a special action isn't an activation cost: what reduces those leaves foretell's
/// {2} alone.
/// CR: 702.143b, 116.1, 602.2b
#[test]
fn foretell_is_not_an_activated_ability() {
    let d = scenario_with(
        cards(SPECIAL),
        Spec { battlefield: vec!["Test Cheaper"], hand: vec!["Test Seer"], ..Spec::default() },
        Spec::default(),
    );
    assert!(offered(&d, in_zone(&d, P0, "hand", "Test Seer")[0]).is_none(), "{{2}} isn't reduced");
}

/// A plotted instant is cast only during its owner's main phase with an empty stack, on a later
/// turn, and its additional costs are still paid.
/// CR: 702.170d, 601.2f, 118.9d
#[test]
fn plotted_instant_timing() {
    let src = r#"(card "Test Plotter" (cost {9}) (types instant) (keyword plot (cost {0}))
  (spell (additional-cost (cost (pay-life 3))) (gain-life you 10)))"#;
    let mut d = scenario_with(cards(src), Spec { hand: vec!["Test Plotter"], ..Spec::default() }, Spec::default());
    let c = in_zone(&d, P0, "hand", "Test Plotter")[0];
    activate(&mut d, c, &yes());
    let c = in_zone(&d, P0, "exile", "Test Plotter")[0];
    assert!(!legal(&d).contains(&Response::Cast(c)), "not this turn");
    run(&mut d, &yes(), |g| g.active_player() == P1 && g.step() == Some(Step::PrecombatMain) && priority_of(g, P0));
    assert!(!legal(&d).contains(&Response::Cast(c)), "not on another player's turn");
    run(&mut d, &yes(), |g| g.turn_number() == 3 && g.step() == Some(Step::Upkeep) && at_priority(g));
    assert!(!legal(&d).contains(&Response::Cast(c)), "not in the upkeep");
    to_main(&mut d, P0);
    announce(&mut d, Response::Cast(c), &yes());
    assert_eq!(d.game.life(P0), 17, "the additional cost");
    run(&mut d, &yes(), settled);
    assert_eq!(d.game.life(P0), 27);
}

/// Suspend's haste lasts until its caster loses control of the creature, and doesn't come back
/// with it; a suspended spell that can't be cast (no target) stays in exile for good.
/// CR: 702.62a, 611.2b
#[test]
fn suspend_haste_and_uncastable() {
    let src = r#"(card "Test Sleeper" (cost {9}) (types creature) (pt 3 3) (keyword suspend 1 (cost {0})))
(card "Test Aimer" (cost {9}) (types sorcery) (keyword suspend 1 (cost {0}))
  (spell (target t (permanents artifact)) (destroy t)))"#;
    let mut d = scenario_with(
        cards(src),
        Spec { hand: vec!["Test Sleeper", "Test Aimer", "Test Steal"], ..Spec::default() },
        Spec { hand: vec!["Test Steal"], ..Spec::default() },
    );
    for n in ["Test Sleeper", "Test Aimer"] {
        let c = in_zone(&d, P0, "hand", n)[0];
        activate(&mut d, c, &yes());
    }
    // The hand-size discards don't take the Steals.
    let keep: Vec<Response> = view(&d)
        .players
        .iter()
        .flat_map(|p| p.hand.clone())
        .filter(|o| name_of(&d, o) != "Test Steal")
        .map(|o| obj(o.id))
        .collect();
    run(&mut d, &prefer(&keep), |g| g.turn_number() == 3 && g.step() == Some(Step::PrecombatMain) && settled(g));
    let o = the(&d, "Test Sleeper");
    let haste = |d: &Driver| d.game.chars(o).unwrap().has("haste");
    assert!(haste(&d));
    let aimer = in_zone(&d, P0, "exile", "Test Aimer");
    assert_eq!(aimer.len(), 1, "remains exiled");
    assert_eq!(counters(&d, aimer[0], "time"), 0);
    run(&mut d, &yes(), |g| priority_of(g, P1));
    cast(&mut d, P1, "Test Steal", &prefer(&[tgt(o)]));
    assert!(!haste(&d), "lost control");
    run(&mut d, &yes(), |g| priority_of(g, P0));
    cast(&mut d, P0, "Test Steal", &prefer(&[tgt(o)]));
    assert_eq!(d.game.chars(o).unwrap().controller, P0);
    assert!(!haste(&d), "for good");
}

/// Madness applies to the cleanup step's discard: the ability triggers, players get priority, and
/// the card may be cast then; declined, it goes to the graveyard.
/// CR: 702.35a, 514.1, 514.3a
#[test]
fn madness_in_the_cleanup_step() {
    let src = r#"(card "Test Mad" (cost {9}) (types instant) (keyword madness {0}) (spell (gain-life you 5)))"#;
    for take in [true, false] {
        let mut d = scenario_with(cards(src), Spec { hand: vec!["Test Mad"], ..Spec::default() }, Spec::default());
        let m = in_zone(&d, P0, "hand", "Test Mad")[0];
        assert!(hand(&d, P0) > 7, "a discard is needed");
        next_turn(&mut d, &Ans { yes: take, ..prefer(&[obj(m)]) });
        assert_eq!(d.game.life(P0), if take { 25 } else { 20 });
        assert_eq!(in_zone(&d, P0, "graveyard", "Test Mad").len(), 1);
    }
}

/// Escape: the card being cast isn't in the graveyard to pay for itself, and a creature that
/// escaped and was blinked didn't escape.
/// CR: 702.138a, 702.138b, 601.2a, 400.7
#[test]
fn escape_cost_and_blink() {
    let src = r#"(card "Test Runner" (cost {9}) (types creature) (pt 3 3)
  (keyword escape (cost (exile-from e (cards-in you graveyard))))
  (static :if (holds this (cast-via escape)) (affect this (modify-pt 2 2))))"#;
    let mut d = scenario_with(cards(src), Spec { graveyard: vec!["Test Runner"], ..Spec::default() }, Spec::default());
    let c = in_zone(&d, P0, "graveyard", "Test Runner")[0];
    if legal(&d).contains(&Response::Cast(c)) {
        announce(&mut d, Response::Cast(c), &yes());
    }
    run(&mut d, &yes(), settled);
    assert!(named(&d, "Test Runner").is_none(), "nothing to exile");
    let mut d = scenario_with(
        cards(src),
        Spec { graveyard: vec!["Test Runner", "Test Bear"], hand: vec!["Test Flicker"], ..Spec::default() },
        Spec::default(),
    );
    let c = in_zone(&d, P0, "graveyard", "Test Runner")[0];
    announce(&mut d, Response::Cast(c), &yes());
    run(&mut d, &yes(), settled);
    let o = the(&d, "Test Runner");
    assert_eq!(pt(&d, o), (5, 5));
    cast(&mut d, P0, "Test Flicker", &prefer(&[tgt(o)]));
    assert_eq!(pt(&d, the(&d, "Test Runner")), (3, 3));
}

// ---------------------------------------------------------------------------------------------
// Keywords: combat

/// Ninjutsu with three players: the Ninja attacks the same player as the creature returned, which
/// goes to its owner's hand (here another player's).
/// CR: 702.49a, 702.49c, 508.4
#[test]
fn ninjutsu_attacks_the_same_player() {
    let src = r#"(card "Test Ninja" (cost {9}) (types creature) (pt 4 4) (keyword ninjutsu {0}))
(card "Test Lend" (cost {0}) (types instant)
  (spell (target t (permanents creature)) (effect :forever (affect t (control you) (add-ability (keyword haste))))))"#;
    let mut d = scenario_with_n(
        cards(src),
        vec![
            Spec { hand: vec!["Test Ninja", "Test Lend"], ..Spec::default() },
            Spec { battlefield: vec!["Test Bear"], ..Spec::default() },
            Spec::default(),
        ],
        Options::default(),
    );
    let bear = the(&d, "Test Bear");
    cast(&mut d, P0, "Test Lend", &prefer(&[tgt(bear)]));
    to_attack(&mut d);
    d.answer(Response::Attack { attacker: bear, defender: P2 });
    let ninja = in_zone(&d, P0, "hand", "Test Ninja")[0];
    done(&mut d);
    run(&mut d, &yes(), |g| g.step() == Some(Step::DeclareBlockers) && priority_of(g, P0));
    activate(&mut d, ninja, &yes());
    assert_eq!(in_zone(&d, P1, "hand", "Test Bear").len(), 1, "to its owner's hand");
    run(&mut d, &yes(), settled);
    let n = the(&d, "Test Ninja");
    assert!(is_tapped(&d, n));
    run(&mut d, &yes(), |g| g.step() == Some(Step::PostcombatMain));
    assert_eq!((d.game.life(P1), d.game.life(P2)), (20, 16));
}

/// Annihilator: the player attacked sacrifices (the controller of an attacked planeswalker), as
/// many permanents as they have; the trigger resolves though the attacker died.
/// CR: 702.86a, 508.5, 608.2h
#[test]
fn annihilator_with_three_players() {
    let src = r#"(card "Test Eater" (cost {0}) (types creature) (pt 7 7) (keyword haste) (keyword annihilator 2))
(card "Test Walker" (cost {0}) (types planeswalker) (loyalty 5))"#;
    let mut d = scenario_with_n(
        cards(src),
        vec![
            Spec { battlefield: vec!["Test Eater", "Forest"], hand: vec!["Test Kill"], ..Spec::default() },
            Spec { battlefield: vec!["Forest", "Forest", "Forest"], ..Spec::default() },
            Spec { battlefield: vec!["Test Walker"], ..Spec::default() },
        ],
        Options::default(),
    );
    let (e, w) = (the(&d, "Test Eater"), the(&d, "Test Walker"));
    to_attack(&mut d);
    d.answer(Response::AttackPlaneswalker { attacker: e, planeswalker: w });
    done(&mut d);
    run(&mut d, &yes(), |g| g.stack_len() == 1 && at_priority(g));
    cast_over(&mut d, P0, "Test Kill", e);
    run(&mut d, &yes(), settled);
    assert!(named(&d, "Test Walker").is_none(), "P2 sacrificed their only permanent");
    assert_eq!(on_bf(&d, "Forest").len(), 4, "nobody else's");
}

/// Bushido triggers once for a creature blocked by two creatures (its "becomes blocked"), and
/// each instance triggers separately.
/// CR: 702.45a, 702.45b, 509.3c
#[test]
fn bushido_blocked_by_two() {
    let src = r#"(card "Test Samurai" (cost {0}) (types creature) (pt 2 2) (keyword bushido 1) (keyword bushido 2))"#;
    let mut d = scenario_with(
        cards(src),
        Spec { battlefield: vec!["Test Samurai"], ..Spec::default() },
        Spec { battlefield: vec!["Test Bear", "Test Bear"], ..Spec::default() },
    );
    let s = the(&d, "Test Samurai");
    to_attack(&mut d);
    d.answer(Response::Attack { attacker: s, defender: P1 });
    done(&mut d);
    run(&mut d, &yes(), |g| {
        g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Declare(DeclareKind::Blockers)))
    });
    for b in on_bf(&d, "Test Bear") {
        d.answer(Response::Block { blocker: b, attacker: s });
    }
    done(&mut d);
    run(&mut d, &yes(), |g| g.step() == Some(Step::DeclareBlockers) && settled(g));
    assert_eq!(pt(&d, s), (5, 5), "+1/+1 and +2/+2 once each");
}

/// `copies`: a copy of a spell put on the stack, by the player who copied it; casting it is
/// another event (magecraft: two abilities).
/// CR: 707.10
#[test]
fn copies_spells() {
    let src = r#"(card "Test Spark" (cost {0}) (types instant) (spell (gain-life you 0)))
(card "Test Mage" (cost {0}) (types enchantment)
  (triggered (casts s (or instant sorcery) :by you) (gain-life you 1))
  (triggered (copies c (or instant sorcery) :by you) (gain-life you 3)))
(card "Test Spy" (cost {0}) (types enchantment) (triggered (copies c any :by (opponents)) (gain-life you 100)))"#;
    let mut d = scenario_with(
        cards(src),
        Spec { battlefield: vec!["Test Mage"], hand: vec!["Test Spark", "Test Twin"], ..Spec::default() },
        Spec { battlefield: vec!["Test Spy"], ..Spec::default() },
    );
    to_main(&mut d, P0);
    let (me, them) = (d.game.life(P0), d.game.life(P1));
    put(&mut d, P0, "Test Spark", &yes());
    let spark = in_zone(&d, P0, "stack", "Test Spark")[0];
    cast(&mut d, P0, "Test Twin", &prefer(&[tgt(spark)]));
    assert_eq!(
        (d.game.life(P0), d.game.life(P1)),
        (me + 1 + 1 + 3, them + 100),
        "two casts and one copy; the opponent sees the copy"
    );
}

/// `activates`: an ability that uses the stack, by whom, of what source, loyalty or not; a mana
/// ability never matches; NAME is the ability, which can be copied.
/// CR: 602.2b, 601.2i, 605.3a, 606.3, 707.10
#[test]
fn activates_abilities() {
    let src = r#"(card "Test Rod" (cost {0}) (types artifact) (activated (cost {0}) (gain-life you 1)))
(card "Test Fuse" (cost {0}) (types artifact) (activated (cost (sacrifice s (permanents (is this)))) (gain-life you 0)))
(card "Test Cycler" (cost {0}) (types artifact) (keyword cycling {0}))
(card "Test Stone" (cost {0}) (types artifact) (activated (cost (tap)) (add-mana you {C})))
(card "Test Walker" (cost {0}) (types planeswalker) (loyalty 3) (loyalty-ability +1 (gain-life you 2)))
(card "Test Loyal" (cost {0}) (types enchantment) (triggered (activates a :by you :loyalty) (gain-life you 10)))
(card "Test Echo" (cost {0}) (types enchantment) (triggered (activates a :by you) (copy-spell a)))
(card "Test Watcher" (cost {0}) (types enchantment)
  (triggered (activates a :by (opponents) :source (s artifact)) (gain-life you 100)))"#;
    let mut d = scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Test Rod", "Test Stone", "Test Walker", "Test Loyal", "Test Echo", "Test Fuse"],
            hand: vec!["Test Cycler"],
            ..Spec::default()
        },
        Spec { battlefield: vec!["Test Watcher"], ..Spec::default() },
    );
    to_main(&mut d, P0);
    let (me, them) = (d.game.life(P0), d.game.life(P1));
    // An artifact's ability: the Rod's 1, its copy's 1; the opponent's Watcher sees an artifact.
    let (rod, walker) = (the(&d, "Test Rod"), the(&d, "Test Walker"));
    activate(&mut d, rod, &yes());
    run(&mut d, &yes(), settled);
    assert_eq!((d.game.life(P0), d.game.life(P1)), (me + 2, them + 100), "copied; watched");
    // 605.3a: a mana ability doesn't use the stack and matches nothing.
    let stone = the(&d, "Test Stone");
    let mana = legal(&d).into_iter().find(|r| matches!(r, Response::ActivateMana { source, .. } if *source == stone));
    d.answer(mana.expect("the Stone's mana ability"));
    run(&mut d, &yes(), settled);
    assert_eq!((d.game.life(P0), d.game.life(P1)), (me + 2, them + 100), "no trigger");
    // A loyalty ability: its 2, its copy's 2, the Loyal's 10; not an artifact's for the Watcher.
    activate(&mut d, walker, &yes());
    run(&mut d, &yes(), settled);
    assert_eq!((d.game.life(P0), d.game.life(P1)), (me + 16, them + 100), "loyalty");
    // 109.2: an artifact card cycled from a hand isn't a permanent: the Watcher doesn't see it.
    let cycler = in_zone(&d, P0, "hand", "Test Cycler")[0];
    let cycle = legal(&d).into_iter().find(|r| matches!(r, Response::Activate { source, .. } if *source == cycler));
    announce(&mut d, cycle.expect("cycling is offered"), &yes());
    run(&mut d, &yes(), settled);
    assert_eq!(d.game.life(P1), them + 100, "a card in hand, not an artifact permanent");
    // A permanent sacrificed to activate its own ability is still read as the artifact it was.
    let fuse = the(&d, "Test Fuse");
    activate(&mut d, fuse, &yes());
    run(&mut d, &yes(), settled);
    assert_eq!(d.game.life(P1), them + 200, "sacrificed as its own cost: still an artifact's ability");
}

/// Counters of any +X/+Y or -X/-Y kind change power and toughness (layer 7c), each sign its own;
/// other kinds don't.
/// CR: 122.1a, 613.4c
#[test]
fn pt_counters_of_every_kind() {
    let src = r#"(card "Test Pump" (cost {0}) (types sorcery)
  (spell (target t (permanents creature))
    (put-counters t +1/+0 2) (put-counters t -0/-1 1) (put-counters t +2/+2 1) (put-counters t charge 3)))"#;
    let mut d = scenario_with(
        cards(src),
        Spec { battlefield: vec!["Test Bear"], hand: vec!["Test Pump"], ..Spec::default() },
        Spec::default(),
    );
    let b = the(&d, "Test Bear");
    to_main(&mut d, P0);
    cast(&mut d, P0, "Test Pump", &prefer(&[tgt(b)]));
    assert_eq!(pt(&d, b), (6, 3), "2/2 +2/+0 -0/-1 +2/+2; charge counters add nothing");
}

/// Flanking: each blocker without flanking gets -1/-1 until end of turn, once per blocker; a
/// blocker with flanking doesn't.
/// CR: 702.25a, 509.3d
#[test]
fn flanking_per_blocker_without_flanking() {
    let src = r#"(card "Test Knight" (cost {0}) (types creature) (pt 2 2) (keyword flanking))
(card "Test Lancer" (cost {0}) (types creature) (pt 2 2) (keyword flanking))"#;
    let mut d = scenario_with(
        cards(src),
        Spec { battlefield: vec!["Test Knight"], ..Spec::default() },
        Spec { battlefield: vec!["Test Bear", "Test Bear", "Test Lancer"], ..Spec::default() },
    );
    let k = the(&d, "Test Knight");
    to_attack(&mut d);
    d.answer(Response::Attack { attacker: k, defender: P1 });
    done(&mut d);
    run(&mut d, &yes(), |g| {
        g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Declare(DeclareKind::Blockers)))
    });
    let blockers = [on_bf(&d, "Test Bear"), vec![the(&d, "Test Lancer")]].concat();
    for &b in &blockers {
        d.answer(Response::Block { blocker: b, attacker: k });
    }
    done(&mut d);
    run(&mut d, &yes(), |g| g.step() == Some(Step::DeclareBlockers) && settled(g));
    for b in on_bf(&d, "Test Bear") {
        assert_eq!(pt(&d, b), (1, 1), "each Bear once");
    }
    assert_eq!(pt(&d, the(&d, "Test Lancer")), (2, 2), "a blocker with flanking doesn't");
}

/// Horsemanship: blocked only by creatures with horsemanship (flying and reach don't count); a
/// creature with horsemanship blocks any creature.
/// CR: 702.31b
#[test]
fn horsemanship_blocks() {
    let src = r#"(card "Test Rider" (cost {0}) (types creature) (pt 2 2) (keyword horsemanship))
(card "Test Guard" (cost {0}) (types creature) (pt 2 2) (keyword horsemanship))
(card "Test Hawk" (cost {0}) (types creature) (pt 2 2) (keyword flying) (keyword reach))"#;
    let mut d = scenario_with(
        cards(src),
        Spec { battlefield: vec!["Test Rider", "Test Bear"], ..Spec::default() },
        Spec { battlefield: vec!["Test Guard", "Test Hawk", "Test Bear"], ..Spec::default() },
    );
    let (rider, bear) = (the(&d, "Test Rider"), in_zone(&d, P0, "battlefield", "Test Bear")[0]);
    let (guard, hawk, theirs) =
        (the(&d, "Test Guard"), the(&d, "Test Hawk"), in_zone(&d, P1, "battlefield", "Test Bear")[0]);
    to_attack(&mut d);
    d.answer(Response::Attack { attacker: rider, defender: P1 });
    d.answer(Response::Attack { attacker: bear, defender: P1 });
    done(&mut d);
    run(&mut d, &yes(), |g| {
        g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Declare(DeclareKind::Blockers)))
    });
    let l = legal(&d);
    let can = |blocker, attacker| l.contains(&Response::Block { blocker, attacker });
    assert!(can(guard, rider), "horsemanship blocks horsemanship");
    assert!(!can(hawk, rider) && !can(theirs, rider), "nothing else does, flying and reach included");
    assert!(can(guard, bear) && can(hawk, bear), "horsemanship blocks any creature");
}

/// Soulshift: as the permanent dies, a Spirit card with mana value N or less from your graveyard,
/// the dead card itself included, may return to your hand.
/// CR: 702.46a
#[test]
fn soulshift_returns_a_small_spirit() {
    let src = r#"(card "Test Shifter" (cost {1}) (types creature) (subtypes spirit) (pt 1 1) (keyword soulshift 3))
(card "Test Wisp" (cost {2}) (types creature) (subtypes spirit) (pt 1 1))
(card "Test Ghost" (cost {4}) (types creature) (subtypes spirit) (pt 1 1))
(card "Test Toad" (cost {1}) (types creature) (subtypes frog) (pt 1 1))"#;
    let mut d = scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Test Shifter"],
            hand: vec!["Test Kill"],
            graveyard: vec!["Test Wisp", "Test Ghost", "Test Toad"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let shifter = the(&d, "Test Shifter");
    to_main(&mut d, P0);
    put(&mut d, P0, "Test Kill", &prefer(&[tgt(shifter)]));
    run(&mut d, &yes(), |g| g.pending().is_some_and(|p| !matches!(p.kind, DecisionKind::Priority)));
    let targets: Vec<Response> = legal(&d).into_iter().filter(|r| matches!(r, Response::Target(_))).collect();
    let card = |name| tgt(in_zone(&d, P0, "graveyard", name)[0]);
    assert!(targets.contains(&card("Test Wisp")) && targets.contains(&card("Test Shifter")), "{targets:?}");
    assert!(!targets.contains(&card("Test Ghost")) && !targets.contains(&card("Test Toad")), "too big, not a Spirit");
    d.answer(card("Test Wisp"));
    run(&mut d, &yes(), settled);
    assert_eq!(in_zone(&d, P0, "hand", "Test Wisp").len(), 1, "returned");
}

/// Landwalk looks at the lands of the player attacked, not of every opponent.
/// CR: 702.14c, 508.5
#[test]
fn landwalk_looks_at_the_defending_player() {
    let src = r#"(card "Test Walker" (cost {0}) (types creature) (pt 2 2) (keyword forestwalk))"#;
    for defender in [P1, P2] {
        let mut d = scenario_with_n(
            cards(src),
            vec![
                Spec { battlefield: vec!["Test Walker", "Forest"], ..Spec::default() },
                Spec { battlefield: vec!["Forest", "Test Bear"], ..Spec::default() },
                Spec { battlefield: vec!["Test Bear"], ..Spec::default() },
            ],
            Options::default(),
        );
        let w = the(&d, "Test Walker");
        to_attack(&mut d);
        d.answer(Response::Attack { attacker: w, defender });
        done(&mut d);
        let mut blockable = false;
        run(&mut d, &yes(), |g| {
            let mut l = Vec::new();
            g.legal(&mut l);
            blockable |= l.iter().any(|r| matches!(r, Response::Block { .. }));
            g.step() == Some(Step::PostcombatMain)
        });
        assert_eq!(blockable, defender == P2, "attacking {defender:?}");
    }
}

const BONDER: &str = r#"(card "Test Bonder" (cost {0}) (types creature) (pt 1 1) (keyword soulbond))
(card "Test Glow" (cost {0}) (types enchantment) (static (affect (permanents (and creature paired)) (modify-pt 5 5))))"#;

/// Soulbond's second ability pairs a creature that enters later; the pair lasts though the
/// soulbond creature loses its abilities (a "for as long as" that doesn't name the ability), and
/// a paired creature isn't offered a second pairing.
/// CR: 702.95a, 702.95d
#[test]
fn soulbond_second_ability_and_lost_ability() {
    let mut d = scenario_with(
        cards(BONDER),
        Spec {
            battlefield: vec!["Test Glow", "Test Bonder"],
            hand: vec!["Test Bear", "Test Bear", "Test Blank"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let b = the(&d, "Test Bonder");
    cast(&mut d, P0, "Test Bear", &yes());
    let first = the(&d, "Test Bear");
    assert_eq!((pt(&d, b), pt(&d, first)), ((6, 6), (7, 7)), "paired");
    cast(&mut d, P0, "Test Bear", &yes());
    let second = *on_bf(&d, "Test Bear").iter().find(|&&o| o != first).unwrap();
    assert_eq!((pt(&d, first), pt(&d, second)), ((7, 7), (2, 2)), "no third");
    cast(&mut d, P0, "Test Blank", &yes());
    assert_eq!((pt(&d, b), pt(&d, first)), ((6, 6), (7, 7)), "still paired");
}

/// Soulbond when the other creature changed controller before the ability resolved: neither
/// becomes paired.
/// CR: 702.95c
#[test]
fn soulbond_partner_stolen_in_response() {
    let mut d = scenario_with(
        cards(BONDER),
        Spec { battlefield: vec!["Test Glow", "Test Bonder"], hand: vec!["Test Bear"], ..Spec::default() },
        Spec { hand: vec!["Test Steal"], ..Spec::default() },
    );
    put(&mut d, P0, "Test Bear", &yes());
    run(&mut d, &yes(), |g| g.battlefield_len() == 3 && g.stack_len() == 1 && priority_of(g, P1));
    let bear = the(&d, "Test Bear");
    cast_over(&mut d, P1, "Test Steal", bear);
    run(&mut d, &yes(), settled);
    assert_eq!((pt(&d, the(&d, "Test Bonder")), pt(&d, bear)), ((1, 1), (2, 2)));
}

// ---------------------------------------------------------------------------------------------
// Keywords: costs and upkeep

/// Two instances of cumulative upkeep trigger separately and count the same age counters: the
/// first costs {1}, the second {2}.
/// CR: 702.24b
#[test]
fn cumulative_upkeep_twice() {
    let src = r#"(card "Test Old" (cost {0}) (types creature) (pt 2 2) (keyword cumulative-upkeep {1}) (keyword cumulative-upkeep {1}))"#;
    let mut d = scenario_with(
        cards(src),
        Spec { battlefield: vec!["Forest", "Forest", "Forest", "Forest"], hand: vec!["Test Old"], ..Spec::default() },
        Spec::default(),
    );
    cast(&mut d, P0, "Test Old", &yes());
    run(&mut d, &yes(), |g| g.turn_number() == 3 && g.step() == Some(Step::Draw));
    let o = the(&d, "Test Old");
    assert_eq!(counters(&d, o, "age"), 2);
    assert_eq!(spent(&d), 3, "{{1}} then {{2}}");
}

/// Cumulative upkeep of a creature stolen with the trigger on the stack: its former controller
/// can't sacrifice it.
/// CR: 702.24a, 701.21a
#[test]
fn cumulative_upkeep_stolen() {
    let src = r#"(card "Test Old" (cost {0}) (types creature) (pt 2 2) (keyword cumulative-upkeep {1}))"#;
    let mut d = scenario_with(
        cards(src),
        Spec { hand: vec!["Test Old"], ..Spec::default() },
        Spec { hand: vec!["Test Steal"], ..Spec::default() },
    );
    cast(&mut d, P0, "Test Old", &yes());
    let keep: Vec<Response> =
        view(&d).players[1].hand.iter().filter(|o| name_of(&d, o) != "Test Steal").map(|o| obj(o.id)).collect();
    run(&mut d, &prefer(&keep), |g| g.turn_number() == 3 && g.stack_len() == 1 && priority_of(g, P1));
    let o = the(&d, "Test Old");
    cast_over(&mut d, P1, "Test Steal", o);
    run(&mut d, &yes(), settled);
    assert!(named(&d, "Test Old").is_some());
    assert_eq!(counters(&d, o, "age"), 1);
}

/// Two instances of affinity each reduce the cost, the generic part only; other players'
/// artifacts don't count.
/// CR: 702.41a, 702.41b, 118.7a
#[test]
fn affinity_twice() {
    let src = r#"(card "Test Thopter" (cost {4}{G}) (types creature) (pt 2 2) (keyword affinity artifact) (keyword affinity artifact))
(card "Test Rock" (cost {0}) (types artifact))"#;
    for rocks in [1, 2, 3] {
        let mut d = scenario_with(
            cards(src),
            Spec {
                battlefield: [vec!["Forest"; 5], vec!["Test Rock"; rocks]].concat(),
                hand: vec!["Test Thopter"],
                ..Spec::default()
            },
            Spec { battlefield: vec!["Test Rock"; 2], ..Spec::default() },
        );
        cast(&mut d, P0, "Test Thopter", &yes());
        assert_eq!(spent(&d), if rocks == 1 { 3 } else { 1 }, "{rocks} artifacts");
    }
}

/// Station by a creature with negative power puts no counter; the creature is tapped all the same.
/// CR: 702.184a, 107.1b
#[test]
fn station_with_negative_power() {
    let src = r#"(card "Test Station" (cost {0}) (types artifact) (keyword station))
(card "Test Weak" (cost {0}) (types creature) (pt -2 3))"#;
    let mut d = scenario_with(
        cards(src),
        Spec { battlefield: vec!["Test Station", "Test Weak"], ..Spec::default() },
        Spec::default(),
    );
    let s = the(&d, "Test Station");
    activate(&mut d, s, &yes());
    run(&mut d, &yes(), settled);
    assert_eq!(counters(&d, s, "charge"), 0);
    assert!(is_tapped(&d, the(&d, "Test Weak")));
}

// ---------------------------------------------------------------------------------------------
// Statements

/// One of several players at random: only among those given, and only players still in the game.
/// CR: 102.2, 800.4a
#[test]
fn choose_random_player_among_opponents() {
    let src = r#"(card "Test Roulette" (cost {0}) (types sorcery)
  (spell (choose-random-player q (opponents)) (lose-life q 1)))"#;
    let mut d = scenario_with_n(
        cards(src),
        vec![
            Spec { hand: vec!["Test Roulette"; 24], ..Spec::default() },
            Spec::default(),
            Spec::default(),
            Spec::default(),
        ],
        Options::default(),
    );
    for _ in 0..16 {
        cast(&mut d, P0, "Test Roulette", &yes());
    }
    let lost = |d: &Driver, p: PlayerId| 20 - d.game.life(p);
    assert_eq!(lost(&d, P0), 0, "you aren't your opponent");
    assert_eq!(lost(&d, P1) + lost(&d, P2) + lost(&d, PlayerId(3)), 16);
    assert!(lost(&d, P1) > 0 && lost(&d, P2) > 0 && lost(&d, PlayerId(3)) > 0, "each of them sometimes");
    let before = lost(&d, P1) + lost(&d, PlayerId(3));
    d.game.concede(P2).unwrap();
    for _ in 0..8 {
        cast(&mut d, P0, "Test Roulette", &yes());
    }
    assert_eq!(lost(&d, P1) + lost(&d, PlayerId(3)), before + 8, "not the player who left");
}

/// A creature type chosen by another player, as a spell resolves: only creature types are offered,
/// and it's read by `subtype-value` and `add-subtype-value`.
/// CR: 205.3m, 608.2d
#[test]
fn choose_creature_type_by_an_opponent() {
    let src = r#"(card "Test Sort" (cost {0}) (types sorcery)
  (spell (target p (opponents)) (choose-creature-type t :by p)
    (destroy (permanents (and creature (subtype-value t))))
    (effect :end-of-turn (affect (permanents creature) (add-subtype-value t)))))
(card "Test Elf" (cost {0}) (types creature) (subtypes elf) (pt 1 1))"#;
    let mut d = scenario_with(
        cards(src),
        Spec { battlefield: vec!["Test Elf", "Test Bear"], hand: vec!["Test Sort"], ..Spec::default() },
        Spec { battlefield: vec!["Test Elf"], ..Spec::default() },
    );
    put(&mut d, P0, "Test Sort", &yes());
    run(&mut d, &yes(), |g| g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::ChooseNumber { .. })));
    assert_eq!(d.decider(), P1);
    let types = d.game.db().creature_types();
    let DecisionKind::ChooseNumber { reason: Reason::CreatureType, min, max } = d.pending() else { panic!() };
    assert_eq!((min, max as usize), (0, types.len() - 1));
    let elf = types.iter().position(|t| t == "elf").unwrap() as u32;
    d.answer(Response::Number(elf));
    run(&mut d, &yes(), settled);
    assert!(named(&d, "Test Elf").is_none(), "both Elves");
    let c = d.game.chars(the(&d, "Test Bear")).unwrap();
    assert!(c.subtypes.iter().any(|s| s == "elf") && c.subtypes.iter().any(|s| s == "bear"));
}

/// `choose-player`: the named player chooses among the given ones; the only candidate isn't asked
/// for; with none nothing happens.
/// CR: 608.2d, 609.3
#[test]
fn choose_player_by_another_player() {
    let src = r#"(card "Test Point" (cost {0}) (types sorcery)
  (spell (target p (opponents)) (choose-player q (opponents p) :by p) (lose-life q 2)
    (choose-player r (except (opponents p) you) :by p) (lose-life r 5)
    (choose-player s (except (players) (players)) :by p) (lose-life s 7)))"#;
    let mut d = scenario_with_n(
        cards(src),
        vec![Spec { hand: vec!["Test Point"], ..Spec::default() }, Spec::default(), Spec::default()],
        Options::default(),
    );
    put(&mut d, P0, "Test Point", &prefer(&[Response::Target(TargetChoice::Player(P1))]));
    run(&mut d, &yes(), |g| g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::ChoosePlayer { .. })));
    assert_eq!(d.decider(), P1);
    let DecisionKind::ChoosePlayer { among, .. } = d.pending() else { panic!() };
    assert_eq!(among.len(), 2);
    d.answer(Response::Player(P0));
    assert!(at_priority(&d.game), "no other question");
    assert_eq!([P0, P1, P2].map(|p| d.game.life(p)), [18, 20, 15]);
}

/// `:up-to` a computed number: 0 or less asks nothing, more than there are lets the player stop at
/// any point; `:count` more than there are takes all of them.
/// CR: 609.3, 107.1b
#[test]
fn choose_numbers_at_the_edges() {
    let src = r#"(card "Test Pick" (cost {0}) (types sorcery)
  (spell
    (choose a (permanents creature) :by you :up-to (- 1 3)) (destroy a)
    (choose n0 (permanents (subtype nothing)) :by you :count 2) (destroy n0)
    (choose-number k :by you :max (- 1 3)) (gain-life you (+ k 1))
    (choose b (permanents creature) :by you :up-to 9) (tap b)
    (for-each i (- 1 3) (gain-life you 100))
    (choose c (permanents creature) :by you :count 9) (put-counters c +1/+1 1)))"#;
    let mut d = scenario_with(
        cards(src),
        Spec { battlefield: vec!["Test Bear"; 3], hand: vec!["Test Pick"], ..Spec::default() },
        Spec::default(),
    );
    put(&mut d, P0, "Test Pick", &yes());
    run(&mut d, &yes(), |g| g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::ChooseObject { .. })));
    let bears = on_bf(&d, "Test Bear");
    assert_eq!(bears.len(), 3, "up to -2: none");
    d.answer(obj(bears[0]));
    d.answer(Response::Done);
    run(&mut d, &yes(), settled);
    assert_eq!(d.game.life(P0), 21);
    assert_eq!(bears.iter().filter(|&&b| is_tapped(&d, b)).count(), 1);
    assert!(bears.iter().all(|&b| counters(&d, b, "+1/+1") == 1), "all three");
}

/// Delayed triggers: `:this-turn` each time until the turn ends, `:once` the next time only,
/// `:next-turn` only during the next turn, without options each time.
/// CR: 603.7, 603.7b
#[test]
fn delayed_options() {
    let src = r#"(card "Test Plan" (cost {0}) (types sorcery)
  (spell
    (delayed (casts s creature) :this-turn (gain-life you 1))
    (delayed (casts s creature) :once (gain-life you 10))
    (delayed (casts s creature) :next-turn (gain-life you 100))
    (delayed (casts s creature) :this-turn :once (gain-life you 1000))
    (delayed (casts s creature) (gain-life you 10000))))
(card "Test Flash" (cost {0}) (types creature) (pt 1 1) (keyword flash))"#;
    let mut d = scenario_with(
        cards(src),
        Spec { hand: vec!["Test Plan", "Test Flash", "Test Flash"], ..Spec::default() },
        Spec { hand: vec!["Test Flash"; 8], ..Spec::default() },
    );
    cast(&mut d, P0, "Test Plan", &yes());
    let mut want = 20;
    cast(&mut d, P0, "Test Flash", &yes());
    want += 1 + 10 + 1000 + 10000;
    assert_eq!(d.game.life(P0), want);
    cast(&mut d, P0, "Test Flash", &yes());
    want += 1 + 10000;
    assert_eq!(d.game.life(P0), want);
    to_main(&mut d, P1);
    for _ in 0..2 {
        cast(&mut d, P1, "Test Flash", &yes());
        want += 100 + 10000;
        assert_eq!(d.game.life(P0), want, "the next turn");
    }
    // The hand-size discard leaves a Flash.
    let keep: Vec<Response> =
        view(&d).players[1].hand.iter().filter(|o| name_of(&d, o) != "Test Flash").map(|o| obj(o.id)).collect();
    next_turn(&mut d, &prefer(&keep));
    run(&mut d, &yes(), |g| g.step() == Some(Step::PrecombatMain) && priority_of(g, P1));
    cast(&mut d, P1, "Test Flash", &yes());
    want += 10000;
    assert_eq!(d.game.life(P0), want, "turn 3");
}

/// "For as long as": the effect ends when its condition fails and doesn't resume.
/// CR: 611.2b
#[test]
fn while_effect_doesnt_resume() {
    let src = r#"(card "Test Hold" (cost {0}) (types artifact)
  (activated (cost {0}) (target t (permanents creature))
    (effect (:while (holds this untapped)) (affect t (modify-pt 3 3))))
  (activated (cost {0} (tap)) (untap this)))"#;
    let mut d = scenario_with(
        cards(src),
        Spec { battlefield: vec!["Test Hold", "Test Bear"], ..Spec::default() },
        Spec::default(),
    );
    let (h, b) = (the(&d, "Test Hold"), the(&d, "Test Bear"));
    let l: Vec<Response> =
        legal(&d).into_iter().filter(|r| matches!(r, Response::Activate { source, .. } if *source == h)).collect();
    announce(&mut d, l[0].clone(), &prefer(&[tgt(b)]));
    run(&mut d, &yes(), settled);
    assert_eq!(pt(&d, b), (5, 5));
    announce(&mut d, l[1].clone(), &yes());
    assert!(is_tapped(&d, h));
    assert_eq!(pt(&d, b), (2, 2), "ended");
    run(&mut d, &yes(), settled);
    assert!(!is_tapped(&d, h));
    assert_eq!(pt(&d, b), (2, 2), "doesn't resume");
}

/// "Until your next turn" when you leave the game: the effect lasts until that turn would have
/// begun.
/// CR: 800.4m
#[test]
fn until_the_next_turn_of_a_player_who_left() {
    let src = r#"(card "Test Boost" (cost {0}) (types sorcery)
  (spell (effect :until-your-next-turn (affect (permanents creature) (modify-pt 3 3)))))
(card "Test Boost End" (cost {0}) (types sorcery)
  (spell (effect :until-end-of-your-next-turn (affect (permanents creature) (modify-pt 3 3)))))"#;
    for name in ["Test Boost", "Test Boost End"] {
        let mut d = scenario_with_n(
            cards(src),
            vec![
                Spec { hand: vec![name], ..Spec::default() },
                Spec { battlefield: vec!["Test Bear"], ..Spec::default() },
                Spec::default(),
            ],
            Options::default(),
        );
        cast(&mut d, P0, name, &yes());
        let b = the(&d, "Test Bear");
        to_main(&mut d, P1);
        d.game.concede(P0).unwrap();
        assert_eq!(pt(&d, b), (5, 5), "{name}: not yet");
        to_main(&mut d, P2);
        assert_eq!(pt(&d, b), (5, 5), "{name}: not yet");
        to_main(&mut d, P1);
        assert_eq!(pt(&d, b), (2, 2), "{name}: P0's turn would have begun");
    }
}

/// "During P's next turn" created during P's own turn: the turn after this one, not this one.
/// CR: 611.2a, 500.1
#[test]
fn during_the_next_turn_of_the_active_player() {
    let src = r#"(card "Test Later" (cost {0}) (types sorcery)
  (spell (effect (:during-next-turn-of you) (affect (permanents creature) (modify-pt 3 3)))))"#;
    let mut d = scenario_with(
        cards(src),
        Spec { hand: vec!["Test Later"], ..Spec::default() },
        Spec { battlefield: vec!["Test Bear"], ..Spec::default() },
    );
    cast(&mut d, P0, "Test Later", &yes());
    let b = the(&d, "Test Bear");
    assert_eq!(pt(&d, b), (2, 2), "not this turn");
    to_main(&mut d, P1);
    assert_eq!(pt(&d, b), (2, 2), "not P1's");
    to_main(&mut d, P0);
    assert_eq!(pt(&d, b), (5, 5));
    to_main(&mut d, P1);
    assert_eq!(pt(&d, b), (2, 2), "over");
}

/// A reflexive trigger chooses its target as it goes on the stack, after the spell resolved; with
/// no legal target it's removed.
/// CR: 603.12, 603.3d
#[test]
fn reflexive_targets() {
    let src = r#"(card "Test Offer" (cost {0}) (types sorcery)
  (spell (as done (may :by you (sacrifice (permanents (and creature (controlled-by you))))))
    (if done (reflexive (target t (permanents (and creature (controlled-by (opponents))))) (destroy t)))))"#;
    for bears in [0, 1] {
        let mut d = scenario_with(
            cards(src),
            Spec { battlefield: vec!["Test Bear"], hand: vec!["Test Offer"], ..Spec::default() },
            Spec { battlefield: vec!["Test Bear"; bears], ..Spec::default() },
        );
        put(&mut d, P0, "Test Offer", &yes());
        let mut asked = false;
        for _ in 0..200 {
            if settled(&d.game) {
                break;
            }
            asked |= matches!(d.pending(), DecisionKind::ChooseTarget { .. });
            step(&mut d, &yes());
        }
        assert_eq!(asked, bears == 1);
        assert!(named(&d, "Test Bear").is_none());
    }
}

/// "Each player sacrifices a creature": the choices in turn order from the active player, then all
/// at once, so each player's creature sees the others die.
/// CR: 101.4, 608.2e, 603.10a
#[test]
fn together_is_one_event_with_three_players() {
    let src = r#"(card "Test Edict" (cost {0}) (types sorcery)
  (spell (together (for-each p (players)
    (choose c (permanents (and creature (controlled-by p))) :by p) (sacrifice c)))))
(card "Test Mourner" (cost {0}) (types creature) (pt 1 1)
  (triggered (dies x creature) (gain-life you 1)))"#;
    let side = || Spec { battlefield: vec!["Test Mourner", "Test Mourner"], ..Spec::default() };
    let mut d = scenario_with_n(
        cards(src),
        vec![side(), Spec { hand: vec!["Test Edict"], ..side() }, side()],
        Options::default(),
    );
    to_main(&mut d, P1);
    put(&mut d, P1, "Test Edict", &yes());
    let mut order = Vec::new();
    for _ in 0..300 {
        if settled(&d.game) {
            break;
        }
        if matches!(d.pending(), DecisionKind::ChooseObject { .. }) {
            order.push(d.decider());
            assert_eq!(on_bf(&d, "Test Mourner").len(), 6, "nothing yet");
        }
        step(&mut d, &yes());
    }
    assert_eq!(order, vec![P1, P2, P0], "from the active player");
    // Each player: two Mourners, each seeing three deaths.
    assert_eq!([P0, P1, P2].map(|p| d.game.life(p)), [26, 26, 26]);
}

/// `as` binds what happened: damage after prevention, life gained after replacement.
/// CR: 615.5, 614.6, 119.3
#[test]
fn as_binds_the_amount_that_happened() {
    let src = r#"(card "Test Sum" (cost {0}) (types sorcery)
  (spell (target t (permanents creature))
    (as a (damage this 5 t)) (put-counters you energy a)
    (as b (gain-life you 2)) (put-counters you poison b)))
(card "Test Shield" (cost {0}) (types enchantment)
  (static (prevent (dealt-damage :to-object (o creature)) :amount 3))
  (static (replace (gains-life you :amount n) (modify (amount (* n 2))))))"#;
    let mut d = scenario_with(
        cards(src),
        Spec { battlefield: vec!["Test Shield"], hand: vec!["Test Sum"], ..Spec::default() },
        Spec { battlefield: vec!["Test Bear"], ..Spec::default() },
    );
    cast(&mut d, P0, "Test Sum", &yes());
    let c = view(&d).players[0].counters.clone();
    let n = |k: &str| c.iter().filter(|x| x.0 == k).map(|x| x.1).sum::<u32>();
    assert_eq!((n("energy"), n("poison")), (2, 4));
}

/// An optional payment its player can't make isn't asked (118.3); one of {0} is.
/// CR: 118.3, 118.5, 118.12
#[test]
fn optional_payments_at_the_edges() {
    let src = r#"(card "Test Toll" (cost {0}) (types sorcery)
  (spell (as a (pay (cost (mana-x 1)) :by you :optional)) (if a (gain-life you 100))
    (as b (pay (cost (mana-x 0)) :by you :optional)) (if b (gain-life you 10))
    (as c (pay (cost (pay-life 35)) :by you :optional)) (if c (gain-life you 1000))
    (as e (pay (cost (discard x (cards-in you hand creature) :count 2)) :by you :optional)) (if e (gain-life you 1))))"#;
    let mut d = scenario_with(
        cards(src),
        Spec { hand: vec!["Test Toll", "Test Bear"], library: Some(vec!["Forest"; 30]), ..Spec::default() },
        Spec::default(),
    );
    put(&mut d, P0, "Test Toll", &yes());
    run(&mut d, &yes(), settled);
    assert_eq!(d.game.life(P0), 30, "only {{0}}");
}

/// "Choose two" whose one mode's target became illegal: the other mode still happens, and what
/// the first does without its target too; a mode without a legal target can't be chosen.
/// CR: 700.2a, 700.2d, 608.2b
#[test]
fn choose_two_modes_with_targets() {
    let src = r#"(card "Test Modal" (cost {0}) (types instant)
  (spell (choose-one :count 2
    (mode (target a (permanents creature)) (put-counters a +1/+1 1) (gain-life you 1))
    (mode (target b (permanents land)) (tap b) (gain-life you 10))
    (mode (target c (permanents planeswalker)) (destroy c) (gain-life you 100)))))"#;
    let mut d = scenario_with(
        cards(src),
        Spec { battlefield: vec!["Test Bear", "Forest"], hand: vec!["Test Modal"], ..Spec::default() },
        Spec { hand: vec!["Test Kill"], ..Spec::default() },
    );
    let c = in_zone(&d, P0, "hand", "Test Modal")[0];
    d.answer(Response::Cast(c));
    assert!(matches!(d.pending(), DecisionKind::ChooseNumber { reason: Reason::Mode, .. }));
    let modes: Vec<Response> = legal(&d).into_iter().filter(|r| matches!(r, Response::Number(_))).collect();
    assert_eq!(modes, vec![Response::Number(3)], "only the first two have targets");
    d.answer(Response::Number(3));
    run(&mut d, &yes(), at_priority);
    let (bear, forest) = (the(&d, "Test Bear"), the(&d, "Forest"));
    respond_as(&mut d, P1);
    cast_over(&mut d, P1, "Test Kill", bear);
    run(&mut d, &yes(), settled);
    assert!(is_tapped(&d, forest));
    assert_eq!(d.game.life(P0), 31, "the gains don't depend on the targets");
}

/// New targets for a spell with two targets: each may be left or changed.
/// CR: 115.7d
#[test]
fn choose_new_targets_one_of_two() {
    let src = r#"(card "Test Pair" (cost {0}) (types sorcery)
  (spell (target a (permanents creature)) (target b (players)) (put-counters a +1/+1 1) (lose-life b 3)))
(card "Test Turn" (cost {0}) (types instant)
  (spell (target s (spells)) (choose-new-targets s)))"#;
    let mut d = scenario_with(
        cards(src),
        Spec { battlefield: vec!["Test Bear"], hand: vec!["Test Pair"], ..Spec::default() },
        Spec { battlefield: vec!["Test Bear"], hand: vec!["Test Turn"], ..Spec::default() },
    );
    let mine = d.find(P0, "Test Bear", true);
    let theirs = d.find(P1, "Test Bear", true);
    let p = |p| Response::Target(TargetChoice::Player(p));
    put(&mut d, P0, "Test Pair", &prefer(&[tgt(mine), p(P1)]));
    let pair = in_zone(&d, P0, "stack", "Test Pair")[0];
    respond_as(&mut d, P1);
    put(&mut d, P1, "Test Turn", &prefer(&[tgt(pair)]));
    run(&mut d, &prefer(&[tgt(mine), p(P0)]), |g| g.stack_len() == 1 && at_priority(g));
    run(&mut d, &yes(), settled);
    assert_eq!((counters(&d, mine, "+1/+1"), counters(&d, theirs, "+1/+1")), (1, 0), "unchanged");
    assert_eq!((d.game.life(P0), d.game.life(P1)), (17, 20), "changed");
}

/// "You may choose new targets for target spell" on an opponent's spell: you choose, not its caster
/// (Deflecting Swat on Assassin's Trophy: the Trophy's caster was asked and kept the commander,
/// 2026-11-29). The new target must be legal for the spell: a permanent an opponent of its caster
/// controls, so another of the retargeting player's own.
/// CR: 115.7d
#[test]
fn choose_new_targets_by_the_effects_controller() {
    let src = r#"(card "Test Kill" (cost {0}) (types instant)
  (spell (target t (permanents (controlled-by (opponents)))) (destroy t)))
(card "Test Turn" (cost {0}) (types instant)
  (spell (target s (spells)) (choose-new-targets s)))"#;
    let mut d = scenario_with(
        cards(src),
        Spec { hand: vec!["Test Kill"], ..Spec::default() },
        Spec { battlefield: vec!["Test Bear", "Test Bear"], hand: vec!["Test Turn"], ..Spec::default() },
    );
    let bears = in_zone(&d, P1, "battlefield", "Test Bear");
    put(&mut d, P0, "Test Kill", &prefer(&[tgt(bears[0])]));
    let kill = in_zone(&d, P0, "stack", "Test Kill")[0];
    respond_as(&mut d, P1);
    put(&mut d, P1, "Test Turn", &prefer(&[tgt(kill)]));
    run(&mut d, &yes(), |g| !at_priority(g));
    assert_eq!(d.decider(), P1, "Test Turn's controller chooses the new target");
    assert!(legal(&d).contains(&tgt(bears[1])), "the other bear is a legal new target");
    run(&mut d, &prefer(&[tgt(bears[1])]), settled);
    assert_eq!(in_zone(&d, P1, "battlefield", "Test Bear"), vec![bears[0]], "the other bear was destroyed");
}

/// At random more than there are: all of them, once each.
/// CR: 701.9b, 609.3
#[test]
fn choose_random_more_than_there_are() {
    let src = r#"(card "Test Wreck" (cost {0}) (types sorcery)
  (spell (target p (opponents)) (choose-random r (cards-in p hand) :count 99) (as e (discard r)) (gain-life you (count e))))"#;
    let mut d = scenario_with(cards(src), Spec { hand: vec!["Test Wreck"], ..Spec::default() }, Spec::default());
    let n = hand(&d, P1) as i64;
    assert!(n > 0);
    cast(&mut d, P0, "Test Wreck", &yes());
    assert_eq!((hand(&d, P1), d.game.life(P0)), (0, 20 + n));
}

/// `let` fixes a value; an object it names is read as it is later.
/// CR: 608.2h, 608.2i
#[test]
fn let_fixes_numbers_not_objects() {
    let src = r#"(card "Test Let" (cost {0}) (types sorcery)
  (spell (target t (permanents creature)) (let n (power t)) (let o t)
    (put-counters t +1/+1 3) (gain-life you n) (gain-life you (* 100 (power o)))))"#;
    let mut d = scenario_with(
        cards(src),
        Spec { battlefield: vec!["Test Bear"], hand: vec!["Test Let"], ..Spec::default() },
        Spec::default(),
    );
    cast(&mut d, P0, "Test Let", &yes());
    assert_eq!(d.game.life(P0), 20 + 2 + 500);
}

// ---------------------------------------------------------------------------------------------
// Cost parts

/// "Return two permanents you control to their owners' hands" as a cost: a stolen one goes to its
/// owner; the ones returned are read as they last existed; with one permanent it can't be paid.
/// CR: 118.3, 400.3, 608.2h
#[test]
fn return_to_hand_as_a_cost() {
    let src = r#"(card "Test Tide" (cost {0}) (types enchantment)
  (activated (cost (return-to-hand r (permanents (and creature (controlled-by you))) :count 2))
    (gain-life you (sum-over o r (power o)))))"#;
    let mut d = scenario_with(
        cards(src),
        Spec { battlefield: vec!["Test Tide", "Test Bear"], hand: vec!["Test Steal"], ..Spec::default() },
        Spec { battlefield: vec!["Test Bear"], ..Spec::default() },
    );
    let tide = the(&d, "Test Tide");
    assert!(offered(&d, tide).is_none(), "one creature");
    let theirs = d.find(P1, "Test Bear", true);
    cast(&mut d, P0, "Test Steal", &prefer(&[tgt(theirs)]));
    activate(&mut d, tide, &yes());
    assert_eq!(on_bf(&d, "Test Bear").len(), 0, "a cost: paid at once");
    assert_eq!(in_zone(&d, P0, "hand", "Test Bear").len(), 1);
    assert_eq!(in_zone(&d, P1, "hand", "Test Bear").len(), 1);
    run(&mut d, &yes(), settled);
    assert_eq!(d.game.life(P0), 24);
}

/// Crew-like costs: a creature that just came under your control may be tapped, one of negative
/// power needn't be and counts against the total; tapped ones can't; a total of 0 can be paid
/// with no creature.
/// CR: 702.122a, 302.6, 107.1b
#[test]
fn tap_power_totals() {
    let src = r#"(card "Test Cart" (cost {0}) (types artifact)
  (activated (cost (tap-power c (permanents (and creature (controlled-by you))) 3)) (gain-life you (count c))))
(card "Test Sled" (cost {0}) (types artifact)
  (activated (cost (tap-power c (permanents (and creature (controlled-by you))) 0)) (gain-life you (+ 5 (count c)))))
(card "Test Ogre" (cost {0}) (types creature) (pt 3 3))
(card "Test Gloom" (cost {0}) (types creature) (pt -1 3))"#;
    let mut d = scenario_with(
        cards(src),
        Spec { battlefield: vec!["Test Cart", "Test Sled", "Test Gloom"], hand: vec!["Test Ogre"], ..Spec::default() },
        Spec::default(),
    );
    let (cart, sled, gloom) = (the(&d, "Test Cart"), the(&d, "Test Sled"), the(&d, "Test Gloom"));
    assert!(offered(&d, cart).is_none());
    cast(&mut d, P0, "Test Ogre", &yes());
    let ogre = the(&d, "Test Ogre");
    activate(&mut d, cart, &prefer(&[obj(ogre), Response::Done]));
    run(&mut d, &yes(), settled);
    assert_eq!(d.game.life(P0), 21);
    assert!(is_tapped(&d, ogre) && !is_tapped(&d, gloom));
    assert!(offered(&d, cart).is_none(), "tapped");
    activate(&mut d, sled, &prefer(&[Response::Done]));
    run(&mut d, &yes(), settled);
    assert_eq!(d.game.life(P0), 26);
}

/// A tap-power choice that can't reach the total any more can be taken back, or is never offered:
/// the player isn't left with a decision that has no legal answer.
/// CR: 702.122a, 601.2h, 734.1
#[test]
fn tap_power_dead_end() {
    let src = r#"(card "Test Cart" (cost {0}) (types artifact)
  (activated (cost (tap-power c (permanents (and creature (controlled-by you))) 3)) (gain-life you (count c))))
(card "Test Ogre" (cost {0}) (types creature) (pt 3 3))
(card "Test Gloom" (cost {0}) (types creature) (pt -1 3))"#;
    let mut d = scenario_with(
        cards(src),
        Spec { battlefield: vec!["Test Cart", "Test Gloom", "Test Ogre"], ..Spec::default() },
        Spec::default(),
    );
    let (cart, ogre, gloom) = (the(&d, "Test Cart"), the(&d, "Test Ogre"), the(&d, "Test Gloom"));
    let a = offered(&d, cart).expect("power 3");
    d.answer(a);
    for _ in 0..20 {
        if at_priority(&d.game) {
            break;
        }
        let l = legal(&d);
        assert!(!l.is_empty(), "a decision with no legal answer: {:?}", d.pending());
        let r = [obj(gloom), obj(ogre)].into_iter().find(|r| l.contains(r)).unwrap_or_else(|| l[0].clone());
        d.answer(r);
    }
    assert!(at_priority(&d.game));
    assert_eq!(d.game.stack_len(), 0, "2 isn't enough: taken back");
    assert!(!is_tapped(&d, ogre) && !is_tapped(&d, gloom));
}

/// "As an additional cost to cast this spell, pay X life": X is announced as it's cast, at most
/// the player's life.
/// CR: 601.2b, 107.3a, 119.4
#[test]
fn pay_x_life_as_an_additional_cost() {
    let src = r#"(card "Test Hatred" (cost {0}) (types instant)
  (spell (additional-cost (cost (pay-life x))) (target t (permanents creature))
    (effect :end-of-turn (affect t (modify-pt x 0)))))"#;
    let mut d = scenario_with(
        cards(src),
        Spec { battlefield: vec!["Test Bear"], hand: vec!["Test Hatred"], ..Spec::default() },
        Spec::default(),
    );
    let b = the(&d, "Test Bear");
    cast(&mut d, P0, "Test Hatred", &Ans { n: 7, ..yes() });
    assert_eq!((d.game.life(P0), pt(&d, b)), (13, (9, 2)));
}

/// A card can't be discarded to pay for itself (it's on the stack), nor one card for two.
/// CR: 601.2a, 118.3
#[test]
fn discard_costs_at_the_edges() {
    let src = r#"(card "Test Scorch" (cost {0}) (types instant)
  (spell (additional-cost (cost (discard c (cards-in you hand creature) :count 2))) (gain-life you (count c))))
(card "Test Self" (cost {0}) (types creature) (pt 1 1)
  (additional-cost (cost (discard c (cards-in you hand creature)))))"#;
    for bears in [0, 1, 3] {
        let mut d = scenario_with(
            cards(src),
            Spec {
                hand: [vec!["Test Scorch", "Test Self"], vec!["Test Bear"; bears]].concat(),
                library: Some(vec!["Forest"; 30]),
                ..Spec::default()
            },
            Spec::default(),
        );
        let o = in_zone(&d, P0, "hand", "Test Self")[0];
        if bears == 0 {
            // Only itself: the casting can't be completed.
            if legal(&d).contains(&Response::Cast(o)) {
                announce(&mut d, Response::Cast(o), &yes());
            }
            run(&mut d, &yes(), settled);
            assert!(named(&d, "Test Self").is_none());
            continue;
        }
        cast(&mut d, P0, "Test Self", &yes());
        assert!(named(&d, "Test Self").is_some());
        assert_eq!(in_zone(&d, P0, "graveyard", "Test Bear").len(), 1);
        let s = in_zone(&d, P0, "hand", "Test Scorch")[0];
        assert_eq!(legal(&d).contains(&Response::Cast(s)), bears == 3, "two creature cards left, or none");
        if bears == 3 {
            cast(&mut d, P0, "Test Scorch", &yes());
            assert_eq!((d.game.life(P0), in_zone(&d, P0, "hand", "Test Bear").len()), (22, 0));
        }
    }
}

/// Milling, removing counters and paying life are possible only with the cards, the counters and
/// the life; all of them may be used up.
/// CR: 701.17b, 118.3, 119.4
#[test]
fn exact_resources() {
    let src = r#"(card "Test Wheel" (cost {0}) (types artifact)
  (activated (cost (mill 3)) (gain-life you 1)))
(card "Test Clip" (cost {0}) (types artifact)
  (static (replace (enters h (is this)) (modify (with-counters charge 3))))
  (activated (cost (remove-counters charge 2)) (gain-life you 1)))
(card "Test Fiend" (cost {0}) (types artifact)
  (activated (cost (pay-life 20)) (gain-life you 1)))"#;
    for (cards_left, ok) in [(3, true), (2, false)] {
        let mut d = scenario_with(
            cards(src),
            Spec {
                battlefield: vec!["Test Wheel", "Test Fiend"],
                hand: vec!["Test Clip"],
                library: Some(vec!["Forest"; 7 + cards_left]),
                ..Spec::default()
            },
            Spec::default(),
        );
        assert_eq!(view(&d).players[0].library as usize, cards_left);
        assert_eq!(offered(&d, the(&d, "Test Wheel")).is_some(), ok);
        cast(&mut d, P0, "Test Clip", &yes());
        let clip = the(&d, "Test Clip");
        activate(&mut d, clip, &yes());
        assert_eq!(counters(&d, clip, "charge"), 1);
        assert!(offered(&d, clip).is_none(), "one left");
        run(&mut d, &yes(), settled);
        assert_eq!(d.game.life(P0), 21);
        let fiend = the(&d, "Test Fiend");
        activate(&mut d, fiend, &yes());
        assert!(offered(&d, fiend).is_none(), "1 life left");
        run(&mut d, &yes(), settled);
        assert_eq!(d.game.life(P0), 2);
    }
}

/// Sacrificing two with {T} of the source: the source itself may be one of them once tapped.
/// "Tap two untapped" isn't {T}: creatures that just came may be tapped.
/// CR: 601.2h, 118.3, 302.6
#[test]
fn sacrifice_two_and_tap_two() {
    let src = r#"(card "Test Altar" (cost {0}) (types artifact)
  (activated (cost (tap) (sacrifice s (permanents (and artifact (controlled-by you))) :count 2)) (gain-life you (count s))))
(card "Test Rock" (cost {0}) (types artifact))
(card "Test Horn" (cost {0}) (types enchantment)
  (activated (cost (tap-untapped t (permanents (and creature (controlled-by you))) :count 2)) (gain-life you 10)))"#;
    let mut d = scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Test Altar", "Test Horn"],
            hand: vec!["Test Rock", "Test Bear", "Test Bear"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let (altar, horn) = (the(&d, "Test Altar"), the(&d, "Test Horn"));
    assert!(offered(&d, altar).is_none(), "only itself");
    cast(&mut d, P0, "Test Rock", &yes());
    activate(&mut d, altar, &yes());
    assert!(named(&d, "Test Altar").is_none() && named(&d, "Test Rock").is_none());
    run(&mut d, &yes(), settled);
    assert_eq!(d.game.life(P0), 22);
    cast(&mut d, P0, "Test Bear", &yes());
    assert!(offered(&d, horn).is_none());
    cast(&mut d, P0, "Test Bear", &yes());
    activate(&mut d, horn, &yes());
    assert!(on_bf(&d, "Test Bear").iter().all(|&b| is_tapped(&d, b)), "though they just came");
    assert!(offered(&d, horn).is_none());
}

// ---------------------------------------------------------------------------------------------
// Card fields

/// A permanent card's additional cost is paid when it's cast without paying its mana cost, and
/// without the resources it can't be cast.
/// CR: 118.8, 118.9d, 601.2f
#[test]
fn additional_cost_of_a_free_permanent() {
    let src = r#"(card "Test Greed" (cost {7}) (types creature) (pt 5 5)
  (additional-cost (cost (sacrifice s (permanents (and creature (controlled-by you)))))))
(card "Test Gift" (cost {0}) (types sorcery)
  (spell (choose c (cards-in you hand (name "Test Greed")) :by you) (play-free c)))"#;
    for bears in [0, 1] {
        let mut d = scenario_with(
            cards(src),
            Spec { battlefield: vec!["Test Bear"; bears], hand: vec!["Test Greed", "Test Gift"], ..Spec::default() },
            Spec::default(),
        );
        cast(&mut d, P0, "Test Gift", &yes());
        assert_eq!(on_bf(&d, "Test Greed").len(), bears);
        assert!(named(&d, "Test Bear").is_none());
    }
}

/// Mana values: a split card's in hand is both halves'; a nonmodal back face has the front's; a
/// prototyped permanent has its own until it leaves.
/// CR: 709.4b, 202.3b, 719.3b, 719.4
#[test]
fn mana_values_of_odd_cards() {
    let src = r#"(card "Test Left // Test Right"
  (half "Test Left" (cost {1}) (types instant) (spell (gain-life you 1)))
  (half "Test Right" (cost {4}) (types instant) (spell (gain-life you 10))))
(card "Test Day" (cost {3}) (types creature) (pt 1 1)
  (activated (cost {0}) (transform this))
  (back-face "Test Night" (types creature) (pt 4 4)))
(card "Test Proto" (cost {7}) (types artifact creature) (pt 6 6) (prototype {G} 1 1))
(card "Test Bounce" (cost {0}) (types instant) (spell (target t (permanents)) (move t :to hand)))"#;
    let mut d = scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Test Day", "Forest"],
            hand: vec!["Test Left // Test Right", "Test Proto", "Test Bounce"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let mv = |d: &Driver, o| d.game.chars(o).unwrap().mana_value;
    let split = in_zone(&d, P0, "hand", "Test Left // Test Right")[0];
    assert_eq!(mv(&d, split), 5);
    let day = the(&d, "Test Day");
    activate(&mut d, day, &yes());
    run(&mut d, &yes(), settled);
    assert_eq!((pt(&d, day), mv(&d, day)), ((4, 4), 3));
    let proto = in_zone(&d, P0, "hand", "Test Proto")[0];
    assert_eq!(mv(&d, proto), 7);
    announce(&mut d, Response::Cast(proto), &Ans { alt: 9, ..yes() });
    run(&mut d, &yes(), settled);
    let o = the(&d, "Test Proto");
    assert_eq!((pt(&d, o), mv(&d, o), d.game.chars(o).unwrap().colors), ((1, 1), 1, 1 << 4));
    cast(&mut d, P0, "Test Bounce", &prefer(&[tgt(o)]));
    let o = in_zone(&d, P0, "hand", "Test Proto")[0];
    assert_eq!((pt(&d, o), mv(&d, o), d.game.chars(o).unwrap().colors), ((6, 6), 7, 0));
}

/// Commander decks: the partner variants pair only with themselves; "can be your commander" on a
/// nonlegendary noncreature; any number, or up to N, of a card.
/// CR: 702.124i, 702.124f, 903.3a, 903.5b
#[test]
fn commander_deck_keywords() {
    let leg = |n: &str, k: &str| {
        format!(r#"(card "{n}" (cost {{G}}) (supertypes legendary) (types creature) (pt 1 1) (keyword {k}))"#)
    };
    let src = [
        leg("Test Cs A", "partner-character-select"),
        leg("Test Cs B", "partner-character-select"),
        leg("Test Fs A", "partner-father-and-son"),
        leg("Test Fs B", "partner-father-and-son"),
        leg("Test Su A", "partner-survivors"),
        leg("Test Su B", "partner-survivors"),
        leg("Test Pa", "partner"),
        r#"(card "Test Walker" (cost {G}) (types planeswalker) (loyalty 3) (keyword can-be-your-commander))
(card "Test Plain Walker" (cost {G}) (supertypes legendary) (types planeswalker) (loyalty 3))
(card "Test Rat" (cost {G}) (types creature) (pt 1 1) (keyword deck-any-number))
(card "Test Dwarf" (cost {G}) (types creature) (pt 1 1) (keyword deck-up-to 7))"#
            .into(),
    ]
    .join("\n");
    let root = tcg_harness::repo_root();
    let mut pool = tcg_harness::pool(&root);
    pool.extend(cards(&src));
    let db = std::sync::Arc::new(CardDb::with_keywords(pool, tcg_harness::keywords(&root)).unwrap());
    let id = |n: &str| db.find(n).unwrap_or_else(|| panic!("{n}"));
    let check = |commanders: &[&str], extra: Vec<&str>| {
        let mut deck: Vec<CardId> = extra.iter().map(|n| id(n)).collect();
        deck.resize(100 - commanders.len(), id("Forest"));
        let player = PlayerSetup { commanders: commanders.iter().map(|n| id(n)).collect(), ..PlayerSetup::deck(deck) };
        let other =
            PlayerSetup { commanders: vec![id("Melira, Sylvok Outcast")], ..PlayerSetup::deck(vec![id("Forest"); 99]) };
        let setup = Setup {
            players: vec![player, other],
            seed: 1,
            limits: Limits::default(),
            options: Options { commander: Some(CommanderOptions::default()), ..Options::default() },
        };
        match Game::new(db.clone(), setup) {
            Ok(_) => String::new(),
            Err(SetupError::Commander(e)) => e,
            Err(e) => panic!("{e:?}"),
        }
    };
    for k in ["Cs", "Fs", "Su"] {
        let (a, b) = (format!("Test {k} A"), format!("Test {k} B"));
        assert_eq!(check(&[&a, &b], vec![]), "", "{k}");
        let e = check(&[&a, "Test Pa"], vec![]);
        assert!(e.contains("702.124"), "{k} with plain partner: {e}");
    }
    assert!(check(&["Test Cs A", "Test Su A"], vec![]).contains("702.124"));
    assert_eq!(check(&["Test Walker"], vec![]), "");
    assert!(check(&["Test Plain Walker"], vec![]).contains("903.3"));
    assert_eq!(check(&["Melira, Sylvok Outcast"], vec!["Test Rat"; 40]), "");
    assert_eq!(check(&["Melira, Sylvok Outcast"], vec!["Test Dwarf"; 7]), "");
    assert!(check(&["Melira, Sylvok Outcast"], vec!["Test Dwarf"; 8]).contains("903.5b"));
}

/// How often the Ring has tempted you: each player's own emblem counts; none is 0.
/// CR: 701.54c, 701.54a
#[test]
fn ring_temptations_per_player() {
    let src = r#"(card "Test Ring" (cost {0}) (types instant) (spell (the-ring-tempts-you)))
(card "Test Count" (cost {0}) (types instant) (spell (gain-life you (ring-temptations))))"#;
    let mut d = scenario_with(
        cards(src),
        Spec { hand: vec!["Test Ring", "Test Ring", "Test Count"], ..Spec::default() },
        Spec { hand: vec!["Test Count"], ..Spec::default() },
    );
    cast(&mut d, P0, "Test Ring", &yes());
    cast(&mut d, P0, "Test Ring", &yes());
    cast(&mut d, P0, "Test Count", &yes());
    to_main(&mut d, P1);
    cast(&mut d, P1, "Test Count", &yes());
    assert_eq!((d.game.life(P0), d.game.life(P1)), (22, 20));
}

/// Flashback granted to cards in every graveyard: each player may cast their own, not another
/// player's, and it's exiled.
/// CR: 702.34a, 601.3
#[test]
fn granted_flashback_in_whose_graveyard() {
    let src = r#"(card "Test Past" (cost {0}) (types enchantment)
  (static (affect (objects graveyard instant) (add-ability (keyword flashback {0})))))
(card "Test Zap" (cost {5}) (types instant) (spell (gain-life you 1)))"#;
    let mut d = scenario_with(
        cards(src),
        Spec { battlefield: vec!["Test Past"], graveyard: vec!["Test Zap"], ..Spec::default() },
        Spec { graveyard: vec!["Test Zap"], ..Spec::default() },
    );
    let (mine, theirs) = (in_zone(&d, P0, "graveyard", "Test Zap")[0], in_zone(&d, P1, "graveyard", "Test Zap")[0]);
    let l = legal(&d);
    assert!(l.contains(&Response::Cast(mine)) && !l.contains(&Response::Cast(theirs)));
    run(&mut d, &yes(), |g| priority_of(g, P1));
    let l = legal(&d);
    assert!(!l.contains(&Response::Cast(mine)) && l.contains(&Response::Cast(theirs)));
    announce(&mut d, Response::Cast(theirs), &yes());
    run(&mut d, &yes(), settled);
    assert_eq!((d.game.life(P1), in_zone(&d, P1, "exile", "Test Zap").len()), (21, 1));
}

/// Storm counts every player's earlier spells, and the copies, which aren't cast, don't count for
/// a later one.
/// CR: 702.40a, 707.10
#[test]
fn storm_counts_all_players_spells() {
    let src = r#"(card "Test Storm" (cost {0}) (types instant) (keyword storm) (spell (gain-life you 1)))
(card "Test Nil" (cost {0}) (types instant) (spell))"#;
    let mut d = scenario_with(
        cards(src),
        Spec { hand: vec!["Test Storm", "Test Storm", "Test Nil"], ..Spec::default() },
        Spec { hand: vec!["Test Nil"], ..Spec::default() },
    );
    put(&mut d, P0, "Test Nil", &yes());
    respond_as(&mut d, P1);
    cast(&mut d, P1, "Test Nil", &yes());
    cast(&mut d, P0, "Test Storm", &yes());
    assert_eq!(d.game.life(P0), 23, "two copies");
    cast(&mut d, P0, "Test Storm", &yes());
    assert_eq!(d.game.life(P0), 27, "three spells before it: three copies");
}

/// A bargained spell's copy is bargained; the cost takes an artifact, an enchantment or a token of
/// yours only.
/// CR: 702.166a, 702.166b, 707.10
#[test]
fn bargained_copy() {
    let src = r#"(card "Test Deal" (cost {0}) (types instant) (keyword bargain)
  (spell (gain-life you 1) (if (holds this (cast-via bargain)) (gain-life you 10))))
(card "Test Rock" (cost {0}) (types artifact))"#;
    let mut d = scenario_with(
        cards(src),
        Spec { battlefield: vec!["Test Rock", "Test Bear"], hand: vec!["Test Deal", "Test Twin"], ..Spec::default() },
        Spec { battlefield: vec!["Test Rock"], ..Spec::default() },
    );
    put(&mut d, P0, "Test Deal", &Ans { opt: 1, ..yes() });
    assert_eq!(on_bf(&d, "Test Rock").len(), 1);
    assert!(named(&d, "Test Bear").is_some());
    let deal = in_zone(&d, P0, "stack", "Test Deal")[0];
    cast(&mut d, P0, "Test Twin", &prefer(&[tgt(deal)]));
    assert_eq!(d.game.life(P0), 42);
}

/// Two instances of echo each ask for their cost; each instance of exalted triggers, another
/// player's don't.
/// CR: 702.30a, 702.83a
#[test]
fn echo_twice_and_exalted_twice() {
    let src = r#"(card "Test Echo" (cost {0}) (types creature) (pt 2 2) (keyword echo (cost {1})) (keyword echo (cost {1})))
(card "Test Noble" (cost {0}) (types creature) (pt 1 1) (keyword exalted) (keyword exalted))"#;
    let mut d = scenario_with(
        cards(src),
        Spec { battlefield: vec!["Forest"; 3], hand: vec!["Test Echo"], ..Spec::default() },
        Spec::default(),
    );
    cast(&mut d, P0, "Test Echo", &yes());
    run(&mut d, &yes(), |g| g.turn_number() == 3 && g.step() == Some(Step::Draw));
    assert!(named(&d, "Test Echo").is_some());
    assert_eq!(spent(&d), 2);
    let mut d = scenario_with(
        cards(src),
        Spec { battlefield: vec!["Test Noble", "Test Noble", "Test Bear"], ..Spec::default() },
        Spec { battlefield: vec!["Test Noble"], ..Spec::default() },
    );
    let b = the(&d, "Test Bear");
    to_attack(&mut d);
    d.answer(Response::Attack { attacker: b, defender: P1 });
    done(&mut d);
    run(&mut d, &yes(), |g| g.step() == Some(Step::DeclareAttackers) && settled(g));
    assert_eq!(pt(&d, b), (6, 6), "four instances of yours");
}

// ---------------------------------------------------------------------------------------------
// Payments during resolution, and together

/// A cost paid during a resolution binds what it was paid with: the sacrificed permanent (as it
/// was), the exiled and discarded cards (as they became); not paid, nothing.
/// CR: 118.12, 608.2h, 400.7j
#[test]
fn a_cost_paid_during_resolution_binds_its_objects() {
    let src = r#"
(card "Test Herb" (cost {0}) (types sorcery)
  (spell (as paid (pay (cost (sacrifice s (permanents (and creature (controlled-by you))))) :by you :optional))
    (if paid (gain-life you (power s)) (move (new-object s) :to battlefield))))
(card "Test Gift" (cost {0}) (types sorcery)
  (spell (as paid (pay (cost (exile-from c (cards-in you graveyard creature))) :by you :optional))
    (if paid (create-token-copy c))))
(card "Test Dump" (cost {0}) (types sorcery)
  (spell (as paid (pay (cost (discard c (cards-in you hand creature) :count 2)) :by you :optional))
    (move c :to battlefield)
    (gain-life you (count c))))
(card "Test Round" (cost {0}) (types sorcery)
  (spell (for-each p (players)
    (as paid (pay (cost (sacrifice s (permanents (and creature (controlled-by p))))) :by p :optional))
    (gain-life p (+ 1 (power s))))))
(card "Test Ward" (cost {0}) (types creature) (pt 1 1)
  (keyword ward (cost (sacrifice w (permanents (and creature (controlled-by you)))))))"#;
    let bf = || Spec { battlefield: vec!["Test Bear"], ..Spec::default() };
    let mut d = scenario_with(cards(src), Spec { hand: vec!["Test Herb"], ..bf() }, Spec::default());
    let old = the(&d, "Test Bear");
    cast(&mut d, P0, "Test Herb", &yes());
    assert_eq!(d.game.life(P0), 22);
    assert_ne!(the(&d, "Test Bear"), old, "a new object");
    let mut d = scenario_with(
        cards(src),
        Spec { hand: vec!["Test Gift"], graveyard: vec!["Test Bear"], ..Spec::default() },
        Spec::default(),
    );
    cast(&mut d, P0, "Test Gift", &yes());
    assert_eq!(on_bf(&d, "Test Bear").len(), 1);
    assert_eq!(in_zone(&d, P0, "exile", "Test Bear").len(), 1);
    let mut d = scenario_with(
        cards(src),
        Spec { hand: vec!["Test Dump", "Test Bear", "Test Bear"], ..Spec::default() },
        Spec::default(),
    );
    cast(&mut d, P0, "Test Dump", &yes());
    assert_eq!((on_bf(&d, "Test Bear").len(), d.game.life(P0)), (2, 22));
    // P0 pays, P1 (no creature) can't: nothing of P0's payment is left for P1.
    let mut d = scenario_with(cards(src), Spec { hand: vec!["Test Round"], ..bf() }, Spec::default());
    cast(&mut d, P0, "Test Round", &yes());
    assert_eq!((d.game.life(P0), d.game.life(P1)), (23, 21));
    // A cost that is a keyword's parameter binds nothing of the program that pays it.
    let mut d = scenario_with(
        cards(src),
        Spec { battlefield: vec!["Test Ward"], ..Spec::default() },
        Spec { battlefield: vec!["Test Bear"], hand: vec!["Test Kill"], ..Spec::default() },
    );
    run(&mut d, &yes(), |g| priority_of(g, P1));
    let w = the(&d, "Test Ward");
    put(&mut d, P1, "Test Kill", &prefer(&[tgt(w)]));
    run(&mut d, &yes(), settled);
    assert!(named(&d, "Test Ward").is_none() && named(&d, "Test Bear").is_none());
}

/// So does the cost of a mana ability.
/// CR: 605.3b, 608.2h
#[test]
fn a_mana_abilitys_cost_binds_its_objects() {
    let src = r#"
(card "Test Altar" (cost {0}) (types artifact)
  (activated (cost (sacrifice s (permanents (and creature (controlled-by you)))))
    (add-mana you {B} :times (power s))))"#;
    let mut d = scenario_with(
        cards(src),
        Spec { battlefield: vec!["Test Altar", "Test Bear"], ..Spec::default() },
        Spec::default(),
    );
    let r = legal(&d).into_iter().find(|r| matches!(r, Response::ActivateMana { .. })).expect("a mana ability");
    announce(&mut d, r, &yes());
    assert_eq!(d.game.pool(P0).iter().sum::<u32>(), 2);
}

/// Cards whose text pays during resolution and reads what was paid.
/// CR: 118.12
#[test]
fn heart_shaped_herb_and_god_pharaohs_gift() {
    let mut d = scenario_with(
        cards(""),
        Spec { battlefield: vec!["Heart-Shaped Herb", "Test Bear", "Forest", "Forest"], ..Spec::default() },
        Spec::default(),
    );
    let h = the(&d, "Heart-Shaped Herb");
    activate(&mut d, h, &yes());
    run(&mut d, &yes(), settled);
    let b = the(&d, "Test Bear");
    assert_eq!(pt(&d, b), (5, 5));
    let mut d = scenario_with(
        cards(""),
        Spec { battlefield: vec!["God-Pharaoh's Gift"], graveyard: vec!["Test Bear"], ..Spec::default() },
        Spec::default(),
    );
    to_attack(&mut d);
    let b = the(&d, "Test Bear");
    assert_eq!(pt(&d, b), (4, 4));
    assert!(d.game.chars(b).unwrap().has("haste"));
}

/// 101.4: a payment inside `together` would happen before the other players chose.
/// And an object that left is in no zone.
/// CR: 101.4, 400.7
#[test]
fn refused_forms() {
    let prelude = tcg_lang::load_prelude(&std::fs::read_to_string("../../cards/prelude.card").unwrap()).unwrap();
    let error = |body: &str| {
        let src = format!(r#"(card "Test Bad" (cost {{0}}) (types sorcery) (spell (target t (permanents)) {body}))"#);
        format!("{:?}", tcg_lang::compile_source(&src, &prelude).expect_err("refused"))
    };
    let e = error("(together (for-each o (opponents) (unless-pays o (cost (pay-life 1)) (draw you 1))))");
    assert!(e.contains("101.4"), "{e}");
    let e = error("(each-player p (if (your-turn) (pay (cost (pay-life 1)) :by p)))");
    assert!(e.contains("101.4"), "{e}");
    let e = error("(if (was t (and creature (not (in-zone battlefield)))) (draw you 1))");
    assert!(e.contains("in-zone"), "{e}");
}

/// Wheel of Potential with Blood Scrivener: the hand is exiled before the cards are drawn, so
/// the first draw is replaced (two cards and 1 life). Paying 1 {E}: both players agree.
/// CR: 121.2, 614.6
#[test]
fn draws_of_a_together_come_after_the_rest() {
    let mut d = scenario_with(
        cards(""),
        Spec {
            battlefield: vec!["Blood Scrivener", "Mountain", "Mountain", "Mountain"],
            hand: vec!["Wheel of Potential", "Test Bear"],
            ..Spec::default()
        },
        Spec { hand: vec!["Test Bear"], ..Spec::default() },
    );
    cast(&mut d, P0, "Wheel of Potential", &Ans { n: 1, ..yes() });
    assert_eq!((hand(&d, P0), d.game.life(P0)), (2, 19));
    assert_eq!((hand(&d, P1), d.game.life(P1)), (1, 20));
    // `as` binds what moved before the draws.
    let src = r#"
(card "Test Wheel" (cost {0}) (types sorcery)
  (spell (as moved (together (exile (cards-in you hand)) (draw you 2)))
    (gain-life you (count (objects exile (is moved))))))"#;
    let mut d =
        scenario_with(cards(src), Spec { hand: vec!["Test Wheel", "Test Bear"], ..Spec::default() }, Spec::default());
    cast(&mut d, P0, "Test Wheel", &yes());
    assert_eq!((hand(&d, P0), in_zone(&d, P0, "exile", "Test Bear").len()), (2, 1));
    assert_eq!(d.game.life(P0), 28, "the Bear and the opening hand, not the cards drawn");
}

/// Court of Ambition: the opponents choose first, then discard or lose life at once; Osseous
/// Sticktwister: each sacrifices, discards or is dealt damage.
/// CR: 101.4
#[test]
fn court_of_ambition_and_osseous_sticktwister() {
    let three = |p0: Spec, p1: Spec, p2: Spec| scenario_with_n(cards(""), vec![p0, p1, p2], Options::default());
    for agree in [true, false] {
        let mut d = three(
            Spec { battlefield: vec!["Swamp"; 4], hand: vec!["Court of Ambition"], ..Spec::default() },
            Spec::default(),
            Spec::default(),
        );
        cast(&mut d, P0, "Court of Ambition", &yes());
        let a = Ans { yes: agree, ..Ans::default() };
        run(&mut d, &a, |g| g.turn_number() == 4 && at_priority(g));
        let discarded = |d: &Driver| [1, 2].map(|p| view(d).players[p].graveyard.len());
        let before = discarded(&d);
        run(&mut d, &a, |g| g.step() == Some(Step::PrecombatMain));
        // P0 is the monarch: two cards, or 6 life.
        let (n, life) = if agree { (2, 20) } else { (0, 14) };
        assert_eq!(discarded(&d), before.map(|x| x + n));
        assert_eq!((d.game.life(P1), d.game.life(P2)), (life, life));
    }
    for agree in [true, false] {
        let mut d = three(
            Spec {
                battlefield: vec!["Osseous Sticktwister"],
                graveyard: vec!["Test Bear", "Forest", "Test Kill", "Test Blank"],
                ..Spec::default()
            },
            Spec { battlefield: vec!["Test Bear"], ..Spec::default() },
            Spec::default(),
        );
        let a = if agree { yes() } else { prefer(&[Response::Done]) };
        run(&mut d, &a, |g| g.turn_number() == 2 && at_priority(g));
        // P1 sacrifices the Bear, P2 discards; or neither does anything.
        let gone = (in_zone(&d, P1, "graveyard", "Test Bear").len(), view(&d).players[2].graveyard.len());
        assert_eq!(gone, if agree { (1, 1) } else { (0, 0) });
        let life = if agree { 20 } else { 18 };
        assert_eq!((d.game.life(P1), d.game.life(P2)), (life, life));
        assert_eq!(d.game.life(P0), if agree { 20 } else { 24 }, "lifelink");
    }
}

// ---------------------------------------------------------------------------------------------
// Casting during a resolution: the resulting spell

const FACES: &str = r#"
(card "Test Sage" (cost {6}) (types creature) (pt 1 1)
  (adventure "Test Boon" (cost {1}) (types sorcery) (spell (gain-life you 10))))
(card "Test Front" (cost {6}) (types creature) (pt 1 1) (layout modal-dfc)
  (back-face "Test Back" (cost {1}) (types sorcery) (spell (gain-life you 10))))
(card "Test Cheap // Test Dear" (half "Test Cheap" (cost {1}) (types sorcery) (spell (gain-life you 10)))
  (half "Test Dear" (cost {6}) (types sorcery) (spell (gain-life you 100))))
(card "Test Expert" (cost {0}) (types instant)
  (spell (choose c (objects hand (and (owned-by you) (as-spell (mana-value <= 3)))) :by you :up-to 1)
    (for-each o c (as s (play-free o :as-spell (mana-value <= 3))) (gain-life you (count s)))))
(card "Test Price" (cost {0}) (types instant)
  (spell (choose c (objects hand (and (owned-by you) (as-spell sorcery))) :by you :up-to 1)
    (for-each o c (cast-paying o (cost (pay-life 1)) :as-spell sorcery))))
(card "Test Any" (cost {0}) (types instant) (spell (choose c (cards-in you hand) :by you) (play-free c)))
(card "Test Ban" (cost {0}) (types enchantment)
  (static (affect (players) (cant-cast (and sorcery (mana-value <= 1))))))"#;

/// "Cast a spell with mana value 3 or less": a card is judged by the face it would be cast as,
/// and only the faces that match are offered; a "can't cast" rule judges the face too.
/// CR: 601.3e, 101.2, 709.3, 712.8c, 716.3a
#[test]
fn free_casts_judge_the_resulting_spell() {
    let play = |how: &'static str, name: &'static str, ban: bool| {
        let mut d = scenario_with(
            cards(FACES),
            Spec { battlefield: if ban { vec!["Test Ban"] } else { vec![] }, hand: vec![how, name], ..Spec::default() },
            Spec::default(),
        );
        cast(&mut d, P0, how, &yes());
        (d.game.life(P0), on_bf(&d, name).len())
    };
    for name in ["Test Sage", "Test Front", "Test Cheap // Test Dear"] {
        assert_eq!(play("Test Expert", name, false), (31, 0), "{name}");
        assert_eq!(play("Test Expert", name, true), (20, 0), "{name}: nothing can be cast");
        assert_eq!(play("Test Price", name, false), (29, 0), "{name}");
        // The split card's other half is a sorcery too, with a bigger mana value.
        let half = name == "Test Cheap // Test Dear";
        assert_eq!(play("Test Price", name, true), (if half { 119 } else { 20 }, 0), "{name}");
        assert_eq!(play("Test Any", name, true), if half { (120, 0) } else { (20, 1) }, "{name}");
    }
}

/// Sorcerous Squall casts the Adventure of a creature card, not an adventurer creature of a
/// sorcery's kind: only instant and sorcery spells.
/// CR: 601.3e
#[test]
fn sorcerous_squall_casts_an_adventure() {
    let mut d = scenario_with(
        cards(FACES),
        Spec { battlefield: vec!["Island"; 9], hand: vec!["Sorcerous Squall"], ..Spec::default() },
        Spec { graveyard: vec!["Test Sage"], ..Spec::default() },
    );
    let sage = in_zone(&d, P1, "graveyard", "Test Sage")[0];
    cast(&mut d, P0, "Sorcerous Squall", &prefer(&[obj(sage)]));
    assert_eq!(d.game.life(P0), 30);
    assert!(named(&d, "Test Sage").is_none());
}

/// A card you don't own is priced and judged as a spell you control.
/// CR: 112.2, 601.3e
#[test]
fn another_players_card_is_judged_as_your_spell() {
    let src = r#"
(card "Test Cheaper" (cost {0}) (types enchantment)
  (static (cost-reduction (and spell (controlled-by you) (not (owned-by you))) 1)))
(card "Test Four" (cost {4}) (types creature) (pt 4 4))
(card "Test Borrow" (cost {0}) (types sorcery)
  (spell (target t (objects graveyard)) (as e (exile t)) (effect :end-of-turn (affect e (may-play)))))"#;
    let mut d = scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Test Cheaper", "Forest", "Forest", "Forest"],
            hand: vec!["Test Borrow"],
            ..Spec::default()
        },
        Spec { graveyard: vec!["Test Four"], ..Spec::default() },
    );
    cast(&mut d, P0, "Test Borrow", &yes());
    let c = in_zone(&d, P1, "exile", "Test Four")[0];
    announce(&mut d, Response::Cast(c), &yes());
    run(&mut d, &yes(), settled);
    assert!(named(&d, "Test Four").is_some());
}

// ---------------------------------------------------------------------------------------------
// "That player" of a trigger

/// P0's `card`; P1 plays a Forest (after putting `others` other lands in), P2 can steal it.
fn land_for_p1(card: &'static str, others: usize) -> Driver {
    let mut d = scenario_with_n(
        cards(
            r#"(card "Test Land" (cost {0}) (types sorcery) (spell (search c you library land 1) (move c :to battlefield) (shuffle you)))"#,
        ),
        vec![
            Spec { battlefield: vec![card], ..Spec::default() },
            Spec { hand: [vec!["Forest"], vec!["Test Land"; others]].concat(), ..Spec::default() },
            Spec { hand: vec!["Test Steal"], ..Spec::default() },
        ],
        Options::default(),
    );
    to_main(&mut d, P1);
    for _ in 0..others {
        cast(&mut d, P1, "Test Land", &yes());
    }
    let land = legal(&d).into_iter().find(|r| matches!(r, Response::PlayLand(_))).expect("a land to play");
    announce(&mut d, land, &yes());
    d
}

/// P2 steals `o`, with P0's trigger on the stack, and all resolves.
fn steal_in_response(d: &mut Driver, o: ObjectId) {
    assert_eq!(d.game.stack_len(), 1, "the trigger");
    run(d, &yes(), |g| priority_of(g, P2));
    cast_over(d, P2, "Test Steal", o);
    assert_eq!(d.game.chars(o).unwrap().controller, P2);
    run(d, &yes(), settled);
}

fn newest_forest(d: &Driver) -> ObjectId {
    *on_bf(d, "Forest").last().unwrap()
}

/// "That player" is who the land entered under, not who controls it as the trigger resolves.
/// CR: 603.10, 603.6a
#[test]
fn enters_under_binds_the_player_then() {
    let mut d = land_for_p1("Polluted Bonds", 0);
    let f = newest_forest(&d);
    steal_in_response(&mut d, f);
    assert_eq!([P0, P1, P2].map(|p| d.game.life(p)), [22, 18, 20]);
}

/// Tunnel Ignus: "that player had another land enter … this turn", rechecked for that player
/// after the land changed controllers; one land isn't enough.
/// CR: 603.4, 603.10
#[test]
fn enters_under_in_an_intervening_if() {
    let mut d = land_for_p1("Tunnel Ignus", 1);
    let f = newest_forest(&d);
    steal_in_response(&mut d, f);
    assert_eq!([P0, P1, P2].map(|p| d.game.life(p)), [20, 17, 20]);
    let d = land_for_p1("Tunnel Ignus", 0);
    assert_eq!(d.game.stack_len(), 0);
}

/// Archaeomancer's Map (ruling 2021-04-16): that opponent must still control more lands.
/// CR: 603.4
#[test]
fn archaeomancers_map_rechecks_that_player() {
    let mut d = land_for_p1("Archaeomancer's Map", 0);
    let f = newest_forest(&d);
    let plains = |d: &Driver| prefer(&in_zone(d, P0, "hand", "Plains").into_iter().map(obj).collect::<Vec<_>>());
    let a = plains(&d);
    run(&mut d, &a, |g| priority_of(g, P2));
    put(&mut d, P2, "Test Steal", &prefer(&[tgt(f)]));
    run(&mut d, &a, settled);
    assert_eq!(on_bf(&d, "Plains").len(), 0, "P1 controls no land now");
    // Not stolen, the land lets P0 put one onto the battlefield.
    let mut d = land_for_p1("Archaeomancer's Map", 0);
    let a = plains(&d);
    run(&mut d, &a, settled);
    assert_eq!(on_bf(&d, "Plains").len(), 1);
}

/// Blood Seeker and Manabarbs name no player but the one the event was about.
/// CR: 603.10, 602.2
#[test]
fn that_player_of_a_creature_and_of_a_tapped_land() {
    let mut d = scenario_with_n(
        cards(""),
        vec![
            Spec { battlefield: vec!["Blood Seeker"], ..Spec::default() },
            Spec { hand: vec!["Test Bear"], ..Spec::default() },
            Spec { hand: vec!["Test Steal"], ..Spec::default() },
        ],
        Options::default(),
    );
    to_main(&mut d, P1);
    put(&mut d, P1, "Test Bear", &yes());
    run(&mut d, &yes(), |g| g.stack_len() == 1 && g.battlefield_len() == 2 && at_priority(g));
    let b = the(&d, "Test Bear");
    steal_in_response(&mut d, b);
    assert_eq!([P0, P1, P2].map(|p| d.game.life(p)), [20, 19, 20]);

    let mut d = scenario_with_n(
        cards(""),
        vec![
            Spec { battlefield: vec!["Manabarbs"], ..Spec::default() },
            Spec { battlefield: vec!["Forest"], ..Spec::default() },
            Spec { hand: vec!["Test Steal"], ..Spec::default() },
        ],
        Options::default(),
    );
    to_main(&mut d, P1);
    let m = legal(&d).into_iter().find(|r| matches!(r, Response::ActivateMana { .. })).expect("a Forest");
    announce(&mut d, m, &yes());
    let f = the(&d, "Forest");
    steal_in_response(&mut d, f);
    assert_eq!([P0, P1, P2].map(|p| d.game.life(p)), [20, 19, 20]);
}

/// A replacement doesn't read whose control the permanent would enter under; and a permanent
/// not tapped for mana isn't tapped by a player the event names.
/// CR: 614.12, 106.12
#[test]
fn under_and_by_are_refused_where_unread() {
    let prelude = tcg_lang::load_prelude(&std::fs::read_to_string("../../cards/prelude.card").unwrap()).unwrap();
    let error = |ability: &str| {
        let src = format!(r#"(card "Test Bad" (cost {{0}}) (types enchantment) {ability})"#);
        format!("{:?}", tcg_lang::compile_source(&src, &prelude).expect_err("refused"))
    };
    let e = error("(static (replace (enters h land :under (p (opponents))) (modify tapped)))");
    assert!(e.contains(":under"), "{e}");
    let e = error("(triggered (becomes-tapped l land :by (p (players))) (draw you 1))");
    assert!(e.contains(":for-mana"), "{e}");
}

// ---------------------------------------------------------------------------------------------
// Play permissions

const FREE: &str = r#"
(card "Test Heist" (cost {0}) (types sorcery)
  (spell (target q (players)) (as e (exile (top-of-library q 1))) (effect :end-of-turn (affect e (may-play :free)))))
(card "Test Hidden Heist" (cost {0}) (types sorcery)
  (spell (target q (players)) (let t (top-of-library q 1)) (look-at you t)
    (move t :to exile :face-down :cause exile)
    (for-each c t (let n (new-object c)) (effect :forever (affect n (may-play :free))))))
(card "Test Offer" (cost {0}) (types sorcery)
  (spell (target q (players)) (as e (exile (top-of-library q 1)))
    (effect :forever (affect e (may-cast :from exile :cost (cost {0}))))))
(card "Test Front" (layout modal-dfc) (cost {9}) (types creature) (pt 1 1)
  (back-face "Test Back" (cost {9}) (types creature) (pt 7 7)))
(card "Test Spell" (layout modal-dfc) (cost {9}) (types creature) (pt 1 1)
  (back-face "Test Cave" (types land)))
(card "Test Shape" (cost {9}) (types artifact creature) (pt 9 9) (prototype {8} 3 2))
(card "Test Knight" (cost {9}) (types creature) (pt 2 2)
  (adventure "Test Errand" (cost {9}) (types instant) (subtypes adventure) (spell (gain-life you 3))))
(card "Test One // Test Two"
  (half "Test One" (cost {9}) (types instant) (spell (gain-life you 1)))
  (half "Test Two" (cost {9}) (types instant) (spell (gain-life you 3))))
(card "Test Veil" (cost {9}) (types enchantment creature) (pt 1 1) (bestow (cost {0})))
(card "Test Bolt" (cost {9}) (types instant) (spell (target p (players)) (damage this 3 p)))
"#;

/// P0 resolves `heist` on P1's library of `card`; the exiled card.
fn heisted(heist: &'static str, card: &'static str) -> (Driver, ObjectId) {
    let mut d = scenario_with(
        cards(FREE),
        Spec { hand: vec![heist, "Test Bear"], ..Spec::default() },
        Spec { library: Some(vec![card; 30]), ..Spec::default() },
    );
    cast(&mut d, P0, heist, &prefer(&[Response::Target(TargetChoice::Player(P1))]));
    let o = view(&d).exile.iter().map(|o| o.id).next().expect("exiled");
    (d, o)
}

/// Cast `o` the way numbered `alt` (the front face is the last), and resolve it.
fn cast_way(d: &mut Driver, o: ObjectId, alt: u32) {
    announce(d, Response::Cast(o), &Ans { alt, ..yes() });
    run(d, &yes(), settled);
}

/// "You may play that card without paying its mana cost": as any face it could be cast as, and
/// for nothing; also with the permission only to cast it.
/// CR: 118.9, 712.8b, 716.3, 709.3, 719.3
#[test]
fn may_play_free_any_face() {
    for heist in ["Test Heist", "Test Hidden Heist", "Test Offer"] {
        for (card, alt, power) in [
            ("Test Front", 0, 7),
            ("Test Front", 1, 1),
            ("Test Shape", 0, 3),
            ("Test Shape", 1, 9),
            ("Test Knight", 1, 2),
        ] {
            let (mut d, o) = heisted(heist, card);
            cast_way(&mut d, o, alt);
            let powers: Vec<_> = d.game.battlefield().iter().filter_map(|&o| d.game.chars(o)?.power).collect();
            assert_eq!(powers, [power], "{heist} {card}");
        }
        for (card, alt) in [("Test Knight", 0), ("Test One // Test Two", 1)] {
            let (mut d, o) = heisted(heist, card);
            cast_way(&mut d, o, alt);
            assert_eq!(d.game.life(P0), 23, "{heist} {card}");
        }
    }
}

/// A land is played, never cast, face down in exile too; a modal card's land back face as well.
/// CR: 305.9, 305.1, 406.3a
#[test]
fn may_play_free_lands() {
    for heist in ["Test Heist", "Test Hidden Heist"] {
        let (mut d, o) = heisted(heist, "Forest");
        assert!(!legal(&d).contains(&Response::Cast(o)), "{heist}");
        announce(&mut d, Response::PlayLand(o), &yes());
        assert_eq!(on_bf(&d, "Forest").len(), 1, "{heist}");
        let (mut d, o) = heisted(heist, "Test Spell");
        assert!(legal(&d).contains(&Response::Cast(o)), "{heist}");
        announce(&mut d, Response::PlayLandBack(o), &yes());
        assert!(named(&d, "Test Cave").is_some(), "{heist}");
    }
    let (d, o) = heisted("Test Offer", "Forest");
    assert!(!legal(&d).contains(&Response::PlayLand(o)), "only to cast it");
}

/// Bestow's cost is an alternative cost, and only one can apply: no way to bestow it.
/// CR: 118.9a, 702.103a
#[test]
fn may_play_free_not_bestowed() {
    for alt in [0, u32::MAX] {
        let (mut d, o) = heisted("Test Heist", "Test Veil");
        cast(&mut d, P0, "Test Bear", &yes());
        cast_way(&mut d, o, alt);
        let v = the(&d, "Test Veil");
        assert!(d.game.chars(v).unwrap().is(tcg_ir::CardType::Creature));
    }
}

/// A spell cast from face down in exile has its text: it's turned face up just before (it was
/// cast with no targets and did nothing). A foretold sorcery too.
/// CR: 406.3a, 708.4, 702.143a
#[test]
fn a_spell_cast_from_face_down_exile_has_its_text() {
    let (mut d, o) = heisted("Test Hidden Heist", "Test Bolt");
    let at = prefer(&[Response::Target(TargetChoice::Player(P1))]);
    announce(&mut d, Response::Cast(o), &at);
    run(&mut d, &yes(), settled);
    assert_eq!(d.game.life(P1), 17);

    let src = r#"(card "Test Omen" (cost {9}) (types sorcery) (keyword foretell (cost {0}))
      (spell (target p (players)) (damage this 3 p)))"#;
    let mut d = scenario_with(
        cards(src),
        Spec { battlefield: vec!["Forest", "Forest"], hand: vec!["Test Omen"], ..Spec::default() },
        Spec::default(),
    );
    let c = in_zone(&d, P0, "hand", "Test Omen")[0];
    activate(&mut d, c, &yes());
    next_turn(&mut d, &yes());
    to_main(&mut d, P0);
    let c = view(&d).exile[0].id;
    announce(&mut d, Response::Cast(c), &at);
    run(&mut d, &yes(), settled);
    assert_eq!(d.game.life(P1), 17, "foretold");
}

// ---------------------------------------------------------------------------------------------
// Players who left

/// What a player who has left the game did this turn is found: spells cast, life lost, damage;
/// they aren't a player for anything else.
/// CR: 800.4i
#[test]
fn turn_history_of_a_player_who_left() {
    let src = r#"
(card "Test Bolt" (cost {0}) (types instant) (spell (target p (players)) (damage this 3 p)))
(card "Test Ask" (cost {0}) (types instant)
  (spell
    (gain-life you (life-lost-this-turn (opponents)))
    (if (dealt-damage-this-turn (opponents)) (gain-life you 100))
    (gain-life you (* 1000 (this-turn (casts s any :by (opponents)))))
    (gain-life you (* 10000 (count (opponents))))))"#;
    let mut d = scenario_with_n(
        cards(src),
        vec![
            Spec { hand: vec!["Test Ask", "Test Bolt"], ..Spec::default() },
            Spec::default(),
            Spec { hand: vec!["Test Bolt"], ..Spec::default() },
        ],
        Options::default(),
    );
    let at = prefer(&[Response::Target(TargetChoice::Player(P2))]);
    cast(&mut d, P0, "Test Bolt", &at);
    run(&mut d, &yes(), |g| priority_of(g, P2));
    put(&mut d, P2, "Test Bolt", &at);
    run(&mut d, &yes(), |g| g.stack_len() == 0 && priority_of(g, P0));
    assert_eq!(d.game.turn_number(), 1);
    d.game.concede(P2).unwrap();
    run(&mut d, &yes(), |g| priority_of(g, P0));
    cast(&mut d, P0, "Test Ask", &yes());
    assert_eq!(d.game.life(P0), 20 + 6 + 100 + 1000 + 10000);
}
