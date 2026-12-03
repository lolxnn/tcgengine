//! Checkpoint B's two language changes, with three players: `:when COND` on an event pattern,
//! judged as the event happens and never again (603.2; unlike `:if`, 603.4), and madness with any
//! cost (702.35a).

use tcg_harness::{Driver, P0, P1, P2, Spec, scenario_with_n};
use tcg_kernel::*;

fn cards(src: &str) -> Vec<tcg_ir::CardDef> {
    let prelude = tcg_lang::load_prelude(&std::fs::read_to_string("../../cards/prelude.card").unwrap()).unwrap();
    tcg_lang::compile_source(src, &prelude).unwrap()
}

fn three(src: &str, p0: Spec) -> Driver {
    let lib = || Some(vec!["Island"; 30]);
    let other = || Spec { library: lib(), ..Spec::default() };
    scenario_with_n(cards(src), vec![Spec { library: lib(), ..p0 }, other(), other()], Options::default())
}

fn legal(d: &Driver) -> Vec<Response> {
    let mut out = Vec::new();
    d.game.legal(&mut out);
    out
}

fn view(d: &Driver) -> View {
    d.game.view(Audience::Omniscient)
}

fn name_of(d: &Driver, o: &ObjectView) -> String {
    o.card.and_then(|c| d.game.db().get(c)).map(|c| c.name.clone()).unwrap_or_default()
}

fn life(d: &Driver, p: PlayerId) -> i64 {
    view(d).players[p.0 as usize].life
}

fn settled(g: &Game) -> bool {
    g.stack_len() == 0 && g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Priority))
}

/// Answer: pass, `yes` (or `no` when `decline`), a payment, or the first legal response.
fn step(d: &mut Driver, decline: bool) {
    let l = legal(d);
    let r = match d.pending() {
        DecisionKind::Priority => Response::Pass,
        DecisionKind::YesNo { .. } => Response::Bool(!decline),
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
        _ => {
            l.iter().find(|r| matches!(r, Response::Bool(b) if *b != decline)).cloned().unwrap_or_else(|| l[0].clone())
        }
    };
    d.answer(r);
}

/// P0 casts a card of its hand and the stack resolves.
fn cast(d: &mut Driver, name: &str, decline: bool) {
    let v = view(d);
    let o = v.players[0].hand.iter().find(|o| name_of(d, o) == name).map(|o| o.id).expect("in hand");
    assert!(legal(d).contains(&Response::Cast(o)), "{name} can't be cast");
    d.answer(Response::Cast(o));
    for _ in 0..2_000 {
        if d.game.pending().is_none() || settled(&d.game) {
            return;
        }
        step(d, decline);
    }
    panic!("never settled at {:?}", d.game.pending());
}

/// Whenever you gain life while you control a Bear, each opponent loses 3 life: with `:when`, judged
/// as the life is gained; with `:if`, also on resolution.
fn watcher(cond: &str) -> String {
    let c = "(exists (permanents (and creature (subtype bear) (controlled-by you))))";
    format!(
        r#"(card "Test Bear" (cost {{0}}) (types creature) (subtypes bear) (pt 2 2))
(card "Test Watcher" (cost {{0}}) (types enchantment)
  (triggered (gains-life you{when}){iff}
    (together (for-each o (opponents) (lose-life o 3)))))
(card "Gain Then Kill" (cost {{0}}) (types sorcery)
  (spell (gain-life you 1) (destroy (permanents (subtype bear)))))
(card "Kill Then Gain" (cost {{0}}) (types sorcery)
  (spell (destroy (permanents (subtype bear))) (gain-life you 1)))"#,
        when = if cond == "when" { format!(" :when {c}") } else { String::new() },
        iff = if cond == "if" { format!(" :if {c}") } else { String::new() },
    )
}

/// The Bear is there as the life is gained and gone when the ability resolves: `:when` was judged
/// then, so the ability resolves; `:if` is checked again and the ability does nothing (603.4).
/// CR: 603.2, 603.4
#[test]
fn when_is_judged_as_the_event_happens_and_not_again() {
    for (cond, lost) in [("when", 3), ("if", 0)] {
        let mut d = three(
            &watcher(cond),
            Spec { battlefield: vec!["Test Bear", "Test Watcher"], hand: vec!["Gain Then Kill"], ..Spec::default() },
        );
        cast(&mut d, "Gain Then Kill", false);
        assert!(view(&d).battlefield.iter().all(|o| name_of(&d, o) != "Test Bear"), "{cond}: the Bear died");
        assert_eq!(life(&d, P0), 21, "{cond}");
        assert_eq!((life(&d, P1), life(&d, P2)), (20 - lost, 20 - lost), "{cond}: each opponent");
    }
}

/// The Bear is gone as the life is gained: the ability doesn't trigger.
/// CR: 603.2
#[test]
fn when_false_as_the_event_happens_does_not_trigger() {
    let mut d = three(
        &watcher("when"),
        Spec { battlefield: vec!["Test Bear", "Test Watcher"], hand: vec!["Kill Then Gain"], ..Spec::default() },
    );
    cast(&mut d, "Kill Then Gain", false);
    assert_eq!((life(&d, P0), life(&d, P1), life(&d, P2)), (21, 20, 20));
}

/// `:when` is refused where nothing judges it as an event happens: a replacement, a count.
#[test]
fn when_is_refused_outside_triggers() {
    let prelude = tcg_lang::load_prelude(&std::fs::read_to_string("../../cards/prelude.card").unwrap()).unwrap();
    for body in [
        "(static (replace (gains-life you :when (your-turn)) (modify (amount 2))))",
        "(static :if (> (this-turn (draws you :when (your-turn))) 0) (affect this (modify-pt 1 1)))",
    ] {
        let src = format!(r#"(card "Test Bad" (cost {{0}}) (types creature) (pt 1 1) {body})"#);
        let e = tcg_lang::compile_source(&src, &prelude).expect_err(body);
        assert!(
            e.iter().any(|e| e.message.contains(":when")),
            "{body}: {:?}",
            e.iter().map(|e| &e.message).collect::<Vec<_>>()
        );
    }
}

const MAD: &str = r#"(card "Test Mad" (cost {9}) (types instant) (keyword madness (cost {R} (pay-life 3)))
  (spell (together (for-each o (opponents) (lose-life o 2)))))
(card "Toss It" (cost {0}) (types sorcery)
  (spell (choose c (cards-in you hand instant) :by you) (discard c)))"#;

/// Madness with a life cost: the discarded card is exiled, and its owner casts it paying {R} and
/// 3 life; declined, it goes to the graveyard.
/// CR: 702.35a, 118.3
#[test]
fn madness_with_a_life_cost() {
    for decline in [false, true] {
        let mut d =
            three(MAD, Spec { battlefield: vec!["Mountain"], hand: vec!["Toss It", "Test Mad"], ..Spec::default() });
        cast(&mut d, "Toss It", decline);
        let v = view(&d);
        assert!(v.exile.is_empty(), "decline {decline}: nothing left in exile");
        assert!(v.players[0].graveyard.iter().any(|o| name_of(&d, o) == "Test Mad"), "decline {decline}");
        if decline {
            assert_eq!((life(&d, P0), life(&d, P1), life(&d, P2)), (20, 20, 20));
        } else {
            assert_eq!((life(&d, P0), life(&d, P1), life(&d, P2)), (17, 18, 18), "paid 3 life; cast");
        }
    }
}
