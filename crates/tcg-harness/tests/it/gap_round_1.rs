//! Gap round 1 (phase 2): the prelude's populate, mobilize, hideaway and airbend, each with three players
//! where the rule involves another player's objects or permissions.

use tcg_harness::{Driver, P0, P1, P2, Spec, scenario_with_n};
use tcg_kernel::*;

fn cards(src: &str) -> Vec<tcg_ir::CardDef> {
    let prelude = tcg_lang::load_prelude(&std::fs::read_to_string("../../cards/prelude.card").unwrap()).unwrap();
    tcg_lang::compile_source(&format!("{COMMON}\n{src}"), &prelude).unwrap()
}

const COMMON: &str = r#"
(card "Test Bear" (cost {0}) (types creature) (subtypes bear) (pt 2 2))
(card "Test Ogre" (cost {5}) (types creature) (subtypes ogre) (pt 3 3))
(card "Test Soldiers" (cost {0}) (types instant)
  (spell (target p (players))
    (create-tokens 1 (token "Soldier" (types creature) (subtypes soldier) (colors white) (pt 1 1)) :under p)))
"#;

fn three(src: &str, p0: Spec, p1: Spec, p2: Spec) -> Driver {
    scenario_with_n(cards(src), vec![p0, p1, p2], Options::default())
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

/// The permanents named `name` that `p` controls.
fn controls(d: &Driver, p: PlayerId, name: &str) -> Vec<ObjectId> {
    view(d).battlefield.iter().filter(|o| o.controller == p && name_of(d, o) == name).map(|o| o.id).collect()
}

fn in_hand(d: &Driver, p: PlayerId, name: &str) -> ObjectId {
    let v = view(d);
    v.players[p.0 as usize].hand.iter().find(|o| name_of(d, o) == name).map(|o| o.id).expect("in hand")
}

fn exiled(d: &Driver) -> Vec<ObjectId> {
    view(d).exile.iter().map(|o| o.id).collect()
}

fn life(d: &Driver, p: PlayerId) -> i64 {
    view(d).players[p.0 as usize].life
}

fn at_priority(g: &Game) -> bool {
    g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Priority))
}

fn settled(g: &Game) -> bool {
    g.stack_len() == 0 && at_priority(g)
}

fn priority_of(g: &Game, p: PlayerId) -> bool {
    at_priority(g) && g.pending().is_some_and(|x| x.decider == p)
}

/// Answer: the preferred responses when legal, else pass, yes, done, a payment, or the first.
fn step(d: &mut Driver, prefer: &[Response]) {
    let l = legal(d);
    if let Some(r) = prefer.iter().find(|r| l.contains(r)) {
        return d.answer(r.clone());
    }
    let r = match d.pending() {
        DecisionKind::Priority => Response::Pass,
        DecisionKind::Declare(_) if l.contains(&Response::Done) => Response::Done,
        DecisionKind::YesNo { .. } => Response::Bool(true),
        DecisionKind::ChooseNumber { min, .. } => Response::Number(min),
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

fn run(d: &mut Driver, prefer: &[Response], mut stop: impl FnMut(&Game) -> bool) {
    for _ in 0..5_000 {
        if d.game.pending().is_none() || stop(&d.game) {
            return;
        }
        step(d, prefer);
    }
    panic!("run never stopped at {:?}", d.game.pending());
}

/// Cast a card of P's hand (P has priority) and let the stack resolve.
fn cast(d: &mut Driver, p: PlayerId, name: &str, prefer: &[Response]) {
    let o = in_hand(d, p, name);
    assert!(legal(d).contains(&Response::Cast(o)), "{name} can't be cast");
    d.answer(Response::Cast(o));
    run(d, prefer, settled);
}

fn tgt_player(p: PlayerId) -> Response {
    Response::Target(TargetChoice::Player(p))
}

fn tgt(o: ObjectId) -> Response {
    Response::Target(TargetChoice::Object(o))
}

fn next_turn(d: &mut Driver) {
    let t = d.game.turn_number();
    run(d, &[], |g| g.turn_number() > t);
}

// ---------------------------------------------------------------------------------------------
// Populate (701.36)

const POPULATE: &str = r#"(card "Test Populate" (cost {0}) (types sorcery) (spell (populate)))"#;

/// Populate copies a creature token you control: one more Soldier, under you.
/// CR: 701.36a
#[test]
fn populate_copies_your_creature_token() {
    let mut d = three(
        POPULATE,
        Spec { hand: vec!["Test Soldiers", "Test Populate"], ..Spec::default() },
        Spec::default(),
        Spec::default(),
    );
    cast(&mut d, P0, "Test Soldiers", &[tgt_player(P0)]);
    assert_eq!(controls(&d, P0, "Soldier").len(), 1);
    cast(&mut d, P0, "Test Populate", &[]);
    assert_eq!(controls(&d, P0, "Soldier").len(), 2, "a copy of the token");
}

/// Another player's creature token isn't yours to populate, and a nontoken creature isn't a token:
/// nothing is created.
/// CR: 701.36a, 701.36b
#[test]
fn populate_without_a_token_of_yours_creates_nothing() {
    let mut d = three(
        POPULATE,
        Spec { battlefield: vec!["Test Bear"], hand: vec!["Test Soldiers", "Test Populate"], ..Spec::default() },
        Spec::default(),
        Spec::default(),
    );
    cast(&mut d, P0, "Test Soldiers", &[tgt_player(P2)]);
    assert_eq!(controls(&d, P2, "Soldier").len(), 1);
    cast(&mut d, P0, "Test Populate", &[]);
    assert_eq!(view(&d).battlefield.len(), 2, "the Bear and P2's Soldier, nothing else");
}

// ---------------------------------------------------------------------------------------------
// Mobilize (702.181)

const MOBILIZER: &str = r#"(card "Test Mobilizer" (cost {0}) (types creature) (pt 1 1) (keyword mobilize 2))"#;

/// Mobilize 2: two 1/1 red Warriors, tapped and attacking, deal their damage; they are sacrificed at the
/// beginning of the next end step and the creature stays.
/// CR: 702.181a
#[test]
fn mobilize_tokens_attack_and_are_sacrificed() {
    let mut d = three(
        MOBILIZER,
        Spec { battlefield: vec!["Test Mobilizer"], ..Spec::default() },
        Spec::default(),
        Spec::default(),
    );
    let m = controls(&d, P0, "Test Mobilizer")[0];
    run(&mut d, &[], |g| g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Declare(DeclareKind::Attackers))));
    d.answer(Response::Attack { attacker: m, defender: P1 });
    let mut warriors = 0;
    let mut tapped = true;
    for _ in 0..200 {
        if d.game.step() == Some(Step::PostcombatMain) {
            break;
        }
        let v = view(&d);
        let ws: Vec<&ObjectView> =
            v.battlefield.iter().filter(|o| o.controller == P0 && name_of(&d, o) == "Warrior").collect();
        if ws.len() > warriors {
            warriors = ws.len();
            tapped = ws.iter().all(|o| o.tapped);
        }
        step(&mut d, &[Response::Done]);
    }
    assert_eq!(warriors, 2);
    assert!(tapped, "they enter tapped");
    assert_eq!(60 - life(&d, P1) - life(&d, P2) - life(&d, P0), 3, "the creature and both Warriors hit");
    assert_eq!(life(&d, P0), 20);
    next_turn(&mut d);
    assert!(controls(&d, P0, "Warrior").is_empty(), "sacrificed at the end step");
    assert_eq!(controls(&d, P0, "Test Mobilizer").len(), 1);
}

// ---------------------------------------------------------------------------------------------
// Hideaway (702.75)

const HIDER: &str = r#"(card "Test Hider" (cost {0}) (types enchantment) (keyword hideaway 3)
  (activated (cost {0}) (for-each c (linked) (may :by you (play-free c)))))"#;

/// Hideaway 3: one of the top three cards is exiled face down, seen by its controller and no one else; the
/// rest go to the bottom; the linked ability plays the exiled card without paying its mana cost.
/// CR: 702.75a, 406.3, 607.2a
#[test]
fn hideaway_exiles_face_down_and_the_linked_ability_plays_it() {
    let mut d = three(
        HIDER,
        Spec { hand: vec!["Test Hider"], library: Some(vec!["Test Ogre"; 20]), ..Spec::default() },
        Spec::default(),
        Spec::default(),
    );
    let lib = view(&d).players[0].library;
    cast(&mut d, P0, "Test Hider", &[]);
    let ex = exiled(&d);
    assert_eq!(ex.len(), 1);
    assert_eq!(view(&d).players[0].library, lib - 1, "two went back to the library");
    let seen = |d: &Driver, by: PlayerId| d.game.view(Audience::Player(by)).exile.iter().any(|o| o.card.is_some());
    assert!(seen(&d, P0), "its controller looked at it");
    assert!(!seen(&d, P1) && !seen(&d, P2), "face down to the others");
    let hider = controls(&d, P0, "Test Hider")[0];
    let r = legal(&d).into_iter().find(|r| matches!(r, Response::Activate { source, .. } if *source == hider));
    d.answer(r.expect("activate"));
    run(&mut d, &[], settled);
    assert_eq!(controls(&d, P0, "Test Ogre").len(), 1, "cast without paying {{5}}");
    assert!(exiled(&d).is_empty());
}

/// A land exiled with hideaway is played with an available land play (305.2), from face down in exile.
/// CR: 702.75a, 406.3a, 305.2
#[test]
fn hideaway_land_is_played() {
    let mut d = three(
        HIDER,
        Spec { hand: vec!["Test Hider"], library: Some(vec!["Forest"; 20]), ..Spec::default() },
        Spec::default(),
        Spec::default(),
    );
    cast(&mut d, P0, "Test Hider", &[]);
    let hider = controls(&d, P0, "Test Hider")[0];
    let r = legal(&d).into_iter().find(|r| matches!(r, Response::Activate { source, .. } if *source == hider));
    d.answer(r.expect("activate"));
    run(&mut d, &[], settled);
    assert_eq!(controls(&d, P0, "Forest").len(), 1, "played");
}

// ---------------------------------------------------------------------------------------------
// Airbend (701.65)

const AIRBEND: &str = r#"(card "Test Airbend" (cost {0}) (types instant)
  (spell (target t (permanents (not land))) (airbend t)))"#;

fn tapped_forests(d: &Driver, p: PlayerId) -> usize {
    view(d).battlefield.iter().filter(|o| o.controller == p && o.tapped && name_of(d, o) == "Forest").count()
}

/// Airbend: the permanent is exiled, and its owner (not the player who airbended it, not a third player)
/// may cast it for {2} rather than its mana cost.
/// CR: 701.65a
#[test]
fn airbend_lets_the_owner_cast_it_for_two() {
    let mut d = three(
        AIRBEND,
        Spec { battlefield: vec!["Forest"; 5], hand: vec!["Test Airbend"], ..Spec::default() },
        Spec { battlefield: vec!["Test Ogre", "Forest", "Forest"], ..Spec::default() },
        Spec { battlefield: vec!["Forest"; 5], ..Spec::default() },
    );
    let ogre = controls(&d, P1, "Test Ogre")[0];
    cast(&mut d, P0, "Test Airbend", &[tgt(ogre)]);
    let ex = exiled(&d);
    assert_eq!(ex.len(), 1, "exiled");
    let card = ex[0];
    assert!(!legal(&d).contains(&Response::Cast(card)), "not the airbender's to cast");
    // P1's turn: its owner casts it for {2}.
    run(&mut d, &[], |g| g.active_player() == P1 && g.step() == Some(Step::PrecombatMain) && priority_of(g, P1));
    assert!(legal(&d).contains(&Response::Cast(card)));
    d.answer(Response::Cast(card));
    run(&mut d, &[], settled);
    assert_eq!(controls(&d, P1, "Test Ogre").len(), 1);
    assert_eq!(tapped_forests(&d, P1), 2, "{{2}}, not {{5}}");
    // P2's turn: never theirs.
    run(&mut d, &[], |g| g.active_player() == P2 && g.step() == Some(Step::PrecombatMain) && priority_of(g, P2));
    assert!(exiled(&d).is_empty());
}

/// A third player can't cast a card airbended from another player while it is in exile.
/// CR: 701.65a
#[test]
fn airbend_permission_is_the_owners_only() {
    let mut d = three(
        AIRBEND,
        Spec { battlefield: vec!["Forest"; 2], hand: vec!["Test Airbend"], ..Spec::default() },
        Spec { battlefield: vec!["Test Ogre"], ..Spec::default() },
        Spec { battlefield: vec!["Forest"; 5], ..Spec::default() },
    );
    let ogre = controls(&d, P1, "Test Ogre")[0];
    cast(&mut d, P0, "Test Airbend", &[tgt(ogre)]);
    let card = exiled(&d)[0];
    run(&mut d, &[], |g| g.active_player() == P2 && g.step() == Some(Step::PrecombatMain) && priority_of(g, P2));
    assert!(!legal(&d).contains(&Response::Cast(card)));
    assert_eq!(exiled(&d), vec![card]);
}
