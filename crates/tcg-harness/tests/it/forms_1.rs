//! Form tests, family "Modifications": each test is one form of the card language (or one of its
//! options) against the rules, with a small test card.

use tcg_harness::{Driver, P0, P1, P2, Spec};
use tcg_kernel::*;

fn cards(src: &str) -> Vec<tcg_ir::CardDef> {
    let prelude = tcg_lang::load_prelude(&std::fs::read_to_string("../../cards/prelude.card").unwrap()).unwrap();
    tcg_lang::compile_source(src, &prelude).unwrap_or_else(|e| panic!("{e:?}"))
}

fn legal(d: &Driver) -> Vec<Response> {
    let mut out = Vec::new();
    d.game.legal(&mut out);
    out
}

fn named(d: &Driver, name: &str) -> Option<ObjectId> {
    d.game.battlefield().iter().copied().find(|&o| d.game.chars(o).is_some_and(|c| c.name == name))
}

fn side<'a>(battlefield: &[&'a str], hand: &[&'a str]) -> Spec<'a> {
    Spec { battlefield: battlefield.to_vec(), hand: hand.to_vec(), ..Spec::default() }
}

fn game(src: &str, sides: Vec<Spec>) -> Driver {
    tcg_harness::scenario_with_n(cards(src), sides, Options::default())
}

fn at_priority(g: &Game) -> bool {
    g.stack_len() == 0 && g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Priority))
}

/// Cast a free spell and let it resolve.
fn cast(d: &mut Driver, p: PlayerId, name: &str, targets: &[TargetChoice]) {
    d.cast(p, name, targets, vec![]);
    d.pass_until(at_priority);
}

fn obj(o: ObjectId) -> TargetChoice {
    TargetChoice::Object(o)
}

fn pt(d: &Driver, o: ObjectId) -> (i32, i32) {
    let c = d.game.chars(o).unwrap();
    (c.power.unwrap_or(-99), c.toughness.unwrap_or(-99))
}

fn poison(d: &Driver, p: PlayerId) -> u32 {
    let v = d.game.view(Audience::Omniscient);
    v.players[p.0 as usize].counters.iter().find(|(k, _)| k == "poison").map_or(0, |x| x.1)
}

fn hand(d: &Driver, p: usize) -> usize {
    d.game.view(Audience::Omniscient).players[p].hand.len()
}

fn mana_of(d: &Driver, o: ObjectId) -> usize {
    legal(d).iter().filter(|r| matches!(r, Response::ActivateMana { source, .. } if *source == o)).count()
}

fn controlled(d: &Driver, p: PlayerId, name: &str) -> Vec<ObjectId> {
    d.game
        .battlefield()
        .iter()
        .copied()
        .filter(|&o| d.game.chars(o).is_some_and(|c| c.controller == p && c.name == name))
        .collect()
}

fn declaring(d: &Driver) -> bool {
    matches!(d.game.pending().map(|p| &p.kind), Some(DecisionKind::Declare(_)))
}

fn done(d: &mut Driver) {
    if legal(d).contains(&Response::Done) {
        d.answer(Response::Done);
    }
}

/// To P0's declaration of attackers.
fn to_attackers(d: &mut Driver) {
    d.pass_until(|g| {
        g.active_player() == P0
            && g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Declare(DeclareKind::Attackers)))
    });
    assert!(declaring(d));
}

fn attack(d: &mut Driver, attacks: &[(ObjectId, PlayerId)]) {
    to_attackers(d);
    for &(attacker, defender) in attacks {
        d.answer(Response::Attack { attacker, defender });
    }
    if declaring(d) {
        done(d);
    }
}

/// To the next declaration of blockers; whether there is one (with nothing to declare there's none).
fn to_blockers(d: &mut Driver) -> bool {
    d.pass_until(|g| {
        matches!(g.step(), Some(Step::CombatDamage | Step::EndOfCombat | Step::PostcombatMain))
            || g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::Declare(DeclareKind::Blockers)))
    });
    declaring(d)
}

/// The (blocker, attacker) pairs offered now.
fn pairs(d: &Driver) -> Vec<(ObjectId, ObjectId)> {
    let mut v: Vec<_> = legal(d)
        .into_iter()
        .filter_map(|r| match r {
            Response::Block { blocker, attacker } => Some((blocker, attacker)),
            _ => None,
        })
        .collect();
    v.sort();
    v
}

/// The pairs offered at the next declaration of blockers.
fn blocks(d: &mut Driver) -> Vec<(ObjectId, ObjectId)> {
    if to_blockers(d) { pairs(d) } else { Vec::new() }
}

fn targets(d: &Driver) -> Vec<TargetChoice> {
    legal(d)
        .into_iter()
        .filter_map(|r| match r {
            Response::Target(t) => Some(t),
            _ => None,
        })
        .collect()
}

/// What `source` may attack, as offered now.
fn attacks_of(d: &Driver, source: ObjectId) -> Vec<Response> {
    legal(d)
        .into_iter()
        .filter(|r| {
            matches!(r, Response::Attack { attacker, .. } | Response::AttackPlaneswalker { attacker, .. }
                if *attacker == source)
        })
        .collect()
}

fn at(attacker: ObjectId, defender: PlayerId) -> Response {
    Response::Attack { attacker, defender }
}

fn end_combat(d: &mut Driver) {
    d.pass_until(|g| g.step() == Some(Step::PostcombatMain));
}

const BEAR: &str = r#"(card "Test Bear" (cost {1}{G}) (types creature) (subtypes bear) (pt 2 2))"#;
const JACE: &str = r#"(card "Test Jace" (cost {2}) (types planeswalker) (loyalty 5))"#;
const MUTE: &str = r#"(card "Test Mute" (cost {0}) (types sorcery)
  (spell (target t (permanents creature)) (effect :end-of-turn (affect t (lose-all-abilities)))))"#;

// ------------------------------------------------------------------------------------------
// Colors (layer 5)

/// `add-colors` keeps the colors the object has; a later `set-colors` replaces them all, and a
/// `set-colors` with an earlier timestamp doesn't.
/// CR: 105.3, 613.1e, 613.7
#[test]
fn add_colors_by_timestamp() {
    let src = format!(
        r#"{BEAR}
(card "Test Addblue" (cost {{0}}) (types sorcery)
  (spell (target t (permanents creature)) (effect :end-of-turn (affect t (add-colors blue black)))))
(card "Test Setred" (cost {{0}}) (types sorcery)
  (spell (target t (permanents creature)) (effect :end-of-turn (affect t (set-colors red)))))"#
    );
    const U: u8 = 2;
    const B: u8 = 4;
    const R: u8 = 8;
    const G: u8 = 16;
    let start =
        || game(&src, vec![side(&["Test Bear"], &["Test Addblue", "Test Setred"]), Spec::default(), Spec::default()]);
    let mut d = start();
    let b = named(&d, "Test Bear").unwrap();
    cast(&mut d, P0, "Test Addblue", &[obj(b)]);
    assert_eq!(d.game.chars(b).unwrap().colors, U | B | G, "in addition to green");
    cast(&mut d, P0, "Test Setred", &[obj(b)]);
    assert_eq!(d.game.chars(b).unwrap().colors, R, "the later set replaces all");
    let mut d = start();
    let b = named(&d, "Test Bear").unwrap();
    cast(&mut d, P0, "Test Setred", &[obj(b)]);
    cast(&mut d, P0, "Test Addblue", &[obj(b)]);
    assert_eq!(d.game.chars(b).unwrap().colors, U | B | R, "added to what was set");
}

/// Two creatures made colorless share no color: intimidate isn't satisfied by a colorless
/// nonartifact creature.
/// CR: 105.2c, 702.13b
#[test]
fn set_colors_colorless_shares_no_color() {
    let src = format!(
        r#"{BEAR}
(card "Test Daunter" (cost {{R}}) (types creature) (pt 2 2) (keyword intimidate))
(card "Test Bleach" (cost {{0}}) (types enchantment)
  (static (affect (permanents creature) (set-colors colorless))))"#
    );
    let mut d = game(&src, vec![side(&["Test Daunter", "Test Bleach"], &[]), side(&["Test Bear"], &[])]);
    let a = named(&d, "Test Daunter").unwrap();
    attack(&mut d, &[(a, P1)]);
    assert_eq!(blocks(&mut d), vec![], "a colorless creature shares no color with it");
}

// ------------------------------------------------------------------------------------------
// Types (layer 4)

/// `add-supertypes`: two of a player's permanents with the same name made legendary are subject
/// to the legend rule, another player's one isn't; the supertypes it had stay.
/// CR: 205.4b, 704.5j, 613.1d
#[test]
fn add_supertypes_legendary() {
    let src = r#"(card "Test Twin" (cost {1}) (supertypes snow) (types artifact))
(card "Test Crown" (cost {0}) (types sorcery)
  (spell (effect :end-of-turn (affect (permanents artifact) (add-supertypes legendary)))))"#;
    let mut d =
        game(src, vec![side(&["Test Twin", "Test Twin"], &["Test Crown"]), side(&["Test Twin"], &[]), Spec::default()]);
    d.cast(P0, "Test Crown", &[], vec![]);
    for _ in 0..20 {
        match d.pending() {
            DecisionKind::Priority if at_priority(&d.game) => break,
            DecisionKind::Priority => d.answer(Response::Pass),
            _ => {
                assert_eq!(d.decider(), P0, "704.5j: its controller chooses");
                let l = legal(&d);
                d.answer(l[0].clone());
            }
        }
    }
    assert_eq!((controlled(&d, P0, "Test Twin").len(), controlled(&d, P1, "Test Twin").len()), (1, 1));
    let o = named(&d, "Test Twin").unwrap();
    let s = d.game.chars(o).unwrap().supertypes.clone();
    assert!(s.contains(&tcg_ir::Supertype::Snow) && s.contains(&tcg_ir::Supertype::Legendary), "{s:?}");
}

const CHOOSER: &str = r#"(card "Test Chooser" (cost {0}) (types enchantment)
  (static (replace (enters _ (is this)) (as-enters (choose-creature-type t :by you) (remember t))))
  (static (affect (permanents (and creature (controlled-by you))) (add-subtype-value (chosen)))))"#;

/// `add-subtype-value (chosen)` adds the chosen type to your creatures only, keeping their types,
/// and to a token made later.
/// CR: 613.1d, 611.3a, 205.1b
#[test]
fn add_subtype_value_chosen() {
    let src = format!(
        r#"{BEAR}{CHOOSER}
(card "Test Maker" (cost {{0}}) (types sorcery)
  (spell (create-tokens 1 (token "Test Tok" (types creature) (subtypes elf) (pt 1 1)))))"#
    );
    let mut d = game(&src, vec![side(&["Test Bear"], &["Test Chooser", "Test Maker"]), side(&["Test Bear"], &[])]);
    d.cast(P0, "Test Chooser", &[], vec![]);
    d.pass_until(|g| !matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Priority)));
    let l = legal(&d);
    d.answer(l[7].clone());
    d.pass_until(at_priority);
    let mine = d.game.chars(d.find(P0, "Test Bear", true)).unwrap().subtypes.clone();
    assert_eq!(mine.len(), 2, "{mine:?}");
    let chosen = mine.iter().find(|s| *s != "bear").unwrap().clone();
    let theirs = d.game.chars(d.find(P1, "Test Bear", true)).unwrap().subtypes.clone();
    assert_eq!(theirs, vec!["bear".to_string()]);
    cast(&mut d, P0, "Test Maker", &[]);
    let t = named(&d, "Test Tok").unwrap();
    assert!(d.game.chars(t).unwrap().subtypes.contains(&chosen));
}

/// A permanent that became a copy of one that chooses a type as it enters has made no choice: it
/// adds no type.
/// CR: 614.12a, 707.2
#[test]
fn add_subtype_value_without_a_choice() {
    let src = format!(
        r#"{BEAR}{CHOOSER}
(card "Test Rock" (cost {{0}}) (types artifact))
(card "Test Become" (cost {{0}}) (types sorcery)
  (spell (target t (permanents artifact)) (target c (permanents enchantment))
    (effect :forever (affect t (copy-of c)))))"#
    );
    let mut d = game(&src, vec![side(&["Test Bear", "Test Rock"], &["Test Become"]), side(&["Test Chooser"], &[])]);
    let rock = named(&d, "Test Rock").unwrap();
    let ch = d.find(P1, "Test Chooser", true);
    cast(&mut d, P0, "Test Become", &[obj(rock), obj(ch)]);
    assert_eq!(d.game.chars(rock).unwrap().name, "Test Chooser");
    let b = named(&d, "Test Bear").unwrap();
    assert_eq!(d.game.chars(b).unwrap().subtypes, vec!["bear".to_string()], "no type was chosen");
}

/// An object can't have a creature type while it isn't a creature: an artifact animated until end
/// of turn and made a Zombie for good isn't a Zombie next turn.
/// CR: 205.3d, 613.1d
#[test]
fn add_subtypes_only_of_its_types() {
    let src = r#"(card "Test Rock" (cost {0}) (types artifact))
(card "Test Wake" (cost {0}) (types sorcery)
  (spell (target t (permanents artifact)) (effect :end-of-turn (affect t (add-types creature) (set-base-pt 3 3)))))
(card "Test Rot" (cost {0}) (types sorcery)
  (spell (target t (permanents creature)) (effect :forever (affect t (add-subtypes zombie)))))"#;
    let mut d = game(src, vec![side(&["Test Rock"], &["Test Wake", "Test Rot"]), Spec::default()]);
    let r = named(&d, "Test Rock").unwrap();
    cast(&mut d, P0, "Test Wake", &[obj(r)]);
    cast(&mut d, P0, "Test Rot", &[obj(r)]);
    assert!(d.game.chars(r).unwrap().subtypes.contains(&"zombie".to_string()));
    d.pass_until(|g| g.turn_number() == 2);
    let c = d.game.chars(r).unwrap();
    assert!(!c.is(tcg_ir::CardType::Creature));
    assert_eq!(c.subtypes, Vec::<String>::new(), "205.3d: a noncreature can't gain a creature type");
}

/// `set-subtypes` of a basic land type on a land: it loses the old land types and its rules-text
/// abilities, keeps an ability another effect gave it earlier, its supertype, and the creature type
/// it has as a land creature.
/// CR: 305.7, 205.1a
#[test]
fn set_subtypes_basic_land_type() {
    let src = r#"(card "Test Grove" (supertypes legendary) (types land creature) (subtypes forest dryad) (pt 1 3)
  (keyword vigilance) (activated (cost (tap)) (add-mana you {C})))
(card "Test Wings" (cost {0}) (types sorcery)
  (spell (target t (permanents land)) (effect :forever (affect t (add-ability (keyword flying))))))
(card "Test Flood" (cost {0}) (types sorcery)
  (spell (target t (permanents land)) (effect :forever (affect t (set-subtypes island)))))"#;
    let mut d = game(src, vec![side(&["Test Grove"], &["Test Wings", "Test Flood"]), Spec::default()]);
    let g = named(&d, "Test Grove").unwrap();
    assert_eq!(mana_of(&d, g), 2);
    cast(&mut d, P0, "Test Wings", &[obj(g)]);
    cast(&mut d, P0, "Test Flood", &[obj(g)]);
    let c = d.game.chars(g).unwrap();
    assert_eq!(c.subtypes, vec!["dryad".to_string(), "island".to_string()]);
    assert!(c.has("flying") && !c.has("vigilance"), "a granted ability stays, the printed one goes");
    assert_eq!(c.supertypes, vec![tcg_ir::Supertype::Legendary]);
    let mana: Vec<ManaAbility> = legal(&d)
        .into_iter()
        .filter_map(|r| match r {
            Response::ActivateMana { source, ability } if source == g => Some(ability),
            _ => None,
        })
        .collect();
    assert_eq!(mana, vec![ManaAbility::Intrinsic(1)], "only {{T}}: Add {{U}}");
}

/// An attacking creature that stops being a creature is removed from combat; its creature types
/// go, and return with the type.
/// CR: 205.1a, 506.4
#[test]
fn remove_types_creature_leaves_combat() {
    let src = r#"(card "Test Golem" (cost {3}) (types artifact creature) (subtypes golem) (pt 3 3))
(card "Test Still" (cost {0}) (types instant)
  (spell (target t (permanents creature)) (effect :end-of-turn (affect t (remove-types creature)))))"#;
    let mut d = game(src, vec![side(&["Test Golem"], &["Test Still"]), Spec::default()]);
    let g = named(&d, "Test Golem").unwrap();
    attack(&mut d, &[(g, P1)]);
    d.pass_until(at_priority);
    cast(&mut d, P0, "Test Still", &[obj(g)]);
    let c = d.game.chars(g).unwrap();
    assert_eq!((c.types.clone(), c.subtypes.clone()), (vec![tcg_ir::CardType::Artifact], vec![]));
    end_combat(&mut d);
    assert_eq!(d.game.life(P1), 20, "removed from combat");
    d.pass_until(|g| g.turn_number() == 2);
    assert_eq!(d.game.chars(g).unwrap().subtypes, vec!["golem".to_string()]);
}

/// `set-types artifact` on a creature: not a creature any more, its creature types go, its
/// artifact types and supertypes stay.
/// CR: 205.1a
#[test]
fn set_types_takes_the_subtypes() {
    let src = r#"(card "Test Walker" (cost {3}) (supertypes legendary) (types artifact creature)
  (subtypes equipment golem) (pt 3 3))
(card "Test Museum" (cost {0}) (types enchantment)
  (static (affect (permanents (and creature (controlled-by you))) (set-types artifact))))"#;
    let d = game(src, vec![side(&["Test Walker", "Test Museum"], &[]), side(&["Test Walker"], &[])]);
    let c = d.game.chars(d.find(P0, "Test Walker", true)).unwrap();
    assert_eq!(c.types, vec![tcg_ir::CardType::Artifact]);
    assert_eq!(c.subtypes, vec!["equipment".to_string()]);
    assert_eq!(c.supertypes, vec![tcg_ir::Supertype::Legendary]);
    let c = d.game.chars(d.find(P1, "Test Walker", true)).unwrap();
    assert_eq!(c.types.len(), 2, "another player's isn't affected");
}

// ------------------------------------------------------------------------------------------
// Power and toughness (layer 7), timestamps, dependencies

const SWITCH: &str = r#"(card "Test Wall" (cost {1}) (types creature) (pt 1 4))
(card "Test Switch" (cost {0}) (types instant)
  (spell (target t (permanents creature)) (effect :end-of-turn (affect t (switch-pt)))))
(card "Test Pump" (cost {0}) (types instant)
  (spell (target t (permanents creature)) (effect :end-of-turn (affect t (modify-pt 2 0)))))
(card "Test Set" (cost {0}) (types instant)
  (spell (target t (permanents creature)) (effect :end-of-turn (affect t (set-base-pt 5 6)))))
(card "Test Count" (cost {0}) (types instant)
  (spell (target t (permanents creature)) (put-counters t +1/+1 1)))"#;

/// `switch-pt` applies after every other change, whenever it was created: a later +2/+0, a later
/// counter and a later base P/T are applied first; two switches cancel.
/// CR: 613.4d, 613.4c, 613.4b
#[test]
fn switch_pt_is_last() {
    let hand = ["Test Switch", "Test Switch", "Test Pump", "Test Set", "Test Count"];
    let mut d = game(SWITCH, vec![side(&["Test Wall"], &hand), Spec::default()]);
    let w = named(&d, "Test Wall").unwrap();
    cast(&mut d, P0, "Test Switch", &[obj(w)]);
    assert_eq!(pt(&d, w), (4, 1));
    cast(&mut d, P0, "Test Pump", &[obj(w)]);
    assert_eq!(pt(&d, w), (4, 3), "1/4, +2/+0, switched");
    cast(&mut d, P0, "Test Count", &[obj(w)]);
    assert_eq!(pt(&d, w), (5, 4));
    cast(&mut d, P0, "Test Set", &[obj(w)]);
    assert_eq!(pt(&d, w), (7, 8), "5/6, +2/+0, +1/+1, switched");
    cast(&mut d, P0, "Test Switch", &[obj(w)]);
    assert_eq!(pt(&d, w), (8, 7), "two switches cancel");
}

/// A 0-power creature switched has toughness 0 and dies.
/// CR: 613.4d, 704.5f
#[test]
fn switch_pt_zero_power_dies() {
    let src = format!(r#"{SWITCH}(card "Test Post" (cost {{1}}) (types creature) (pt 0 4))"#);
    let mut d = game(&src, vec![side(&["Test Post"], &["Test Switch"]), Spec::default()]);
    let w = named(&d, "Test Post").unwrap();
    cast(&mut d, P0, "Test Switch", &[obj(w)]);
    assert!(named(&d, "Test Post").is_none());
}

/// `set-base-toughness` sets the toughness only, in layer 7b: counters and bonuses apply on top,
/// and a later set-base-pt replaces it.
/// CR: 613.4b, 613.4c
#[test]
fn set_base_toughness_layers() {
    let src = format!(
        r#"{SWITCH}(card "Test Firm" (cost {{0}}) (types sorcery)
  (spell (target t (permanents creature)) (effect :end-of-turn (affect t (set-base-toughness 9)))))"#
    );
    let hand = ["Test Count", "Test Firm", "Test Pump", "Test Set"];
    let mut d = game(&src, vec![side(&["Test Wall"], &hand), Spec::default()]);
    let w = named(&d, "Test Wall").unwrap();
    cast(&mut d, P0, "Test Count", &[obj(w)]);
    cast(&mut d, P0, "Test Firm", &[obj(w)]);
    assert_eq!(pt(&d, w), (2, 10));
    cast(&mut d, P0, "Test Pump", &[obj(w)]);
    assert_eq!(pt(&d, w), (4, 10));
    cast(&mut d, P0, "Test Set", &[obj(w)]);
    assert_eq!(pt(&d, w), (8, 7));
}

/// The effect of a static ability granted by a later effect has that later timestamp, not its
/// object's: a creature older than "creatures are 3/3" that gains "creatures are 1/1" makes them
/// 1/1.
/// CR: 613.7a
#[test]
fn granted_static_has_the_grants_timestamp() {
    let src = format!(
        r#"{BEAR}
(card "Test Threes" (cost {{0}}) (types enchantment) (static (affect (permanents creature) (set-base-pt 3 3))))
(card "Test Gift" (cost {{0}}) (types sorcery)
  (spell (target t (permanents creature))
    (effect :forever
      (affect t (add-ability (static (affect (permanents creature) (set-base-pt 1 1))))))))"#
    );
    let mut d = game(&src, vec![side(&["Test Bear", "Test Threes"], &["Test Gift"]), Spec::default()]);
    let b = named(&d, "Test Bear").unwrap();
    assert_eq!(pt(&d, b), (3, 3));
    cast(&mut d, P0, "Test Gift", &[obj(b)]);
    assert_eq!(pt(&d, b), (1, 1), "613.7a: the later of the object's and the granting effect's timestamps");
}

const FOLLOWER: &str = r#"(card "Test Big" (cost {1}) (types creature) (pt 2 2))
(card "Test Follower" (cost {1}) (types creature) (pt 1 1)
  (static (affect this (modify-pt (max-over k (permanents (name "Test Big")) (power k)) 0))))
(card "Test Anthem" (cost {0}) (types enchantment) (static (affect (permanents (name "Test Big")) (modify-pt 3 0))))
(card "Test Count" (cost {0}) (types instant)
  (spell (target t (permanents creature)) (put-counters t +1/+1 1)))"#;

/// "+X/+0 where X is Big's power" depends on an effect that changes Big's power (applying it
/// changes what the first does), so it waits for it even with an earlier timestamp.
/// CR: 613.8a, 613.8b, 613.4c
#[test]
fn modify_pt_depends_on_a_changed_power() {
    for bf in [["Test Anthem", "Test Big", "Test Follower"], ["Test Follower", "Test Big", "Test Anthem"]] {
        let d = game(FOLLOWER, vec![side(&bf, &[]), Spec::default()]);
        let f = named(&d, "Test Follower").unwrap();
        assert_eq!(pt(&d, f), (6, 1), "1 + Big's 5: {bf:?}");
    }
}

/// The same with a +1/+1 counter on Big, which modifies its power in the same sublayer.
/// CR: 613.8a, 613.4c
#[test]
fn modify_pt_reads_a_power_with_counters() {
    let mut d = game(FOLLOWER, vec![side(&["Test Follower", "Test Big"], &["Test Count"]), Spec::default()]);
    let f = named(&d, "Test Follower").unwrap();
    let big = named(&d, "Test Big").unwrap();
    cast(&mut d, P0, "Test Count", &[obj(big)]);
    assert_eq!(pt(&d, big), (3, 3));
    assert_eq!(pt(&d, f), (4, 1), "1 + Big's 3");
}

/// A characteristic-defining power that reads another one waits for it, whichever is older.
/// CR: 613.8a, 613.4a, 604.3
#[test]
fn cda_pt_depends_on_another_cda() {
    let src = r#"(card "Test Echo" (cost {1}) (types creature) (pt 0 0)
  (static (affect this (cda-pt (max-over k (permanents (name "Test Source")) (power k)) 4))))
(card "Test Source" (cost {1}) (types creature) (pt 0 0)
  (static (affect this (cda-pt (count (permanents creature)) 4))))"#;
    for bf in [["Test Source", "Test Echo"], ["Test Echo", "Test Source"]] {
        let d = game(src, vec![side(&bf, &[]), Spec::default()]);
        assert_eq!(pt(&d, named(&d, "Test Echo").unwrap()), (2, 4), "{bf:?}");
    }
}

/// One effect with a part that changes characteristics and a part that doesn't: each part's set
/// is determined on its own, so a creature that arrives later isn't pumped but can't be blocked.
/// CR: 611.2c
#[test]
fn mixed_effect_sets_are_independent() {
    let src = format!(
        r#"{BEAR}
(card "Test Charge" (cost {{0}}) (types sorcery)
  (spell (effect :end-of-turn (affect (permanents (and creature (controlled-by you))) (modify-pt 1 1) (unblockable)))))
(card "Test Runner" (cost {{0}}) (types creature) (pt 1 1) (keyword haste))"#
    );
    let mut d = game(&src, vec![side(&["Test Bear"], &["Test Charge", "Test Runner"]), side(&["Test Bear"], &[])]);
    cast(&mut d, P0, "Test Charge", &[]);
    cast(&mut d, P0, "Test Runner", &[]);
    let r = named(&d, "Test Runner").unwrap();
    assert_eq!(pt(&d, r), (1, 1), "its set was fixed");
    attack(&mut d, &[(r, P1)]);
    assert_eq!(blocks(&mut d), vec![], "the rules part applies to it");
}

/// "Loses all abilities" in layer 6 removes a characteristic-defining P/T before layer 7a.
/// CR: 613.1f, 613.4a, 604.3
#[test]
fn lose_all_abilities_removes_cda_pt() {
    let src = format!(
        r#"{MUTE}(card "Test Star" (cost {{1}}) (types creature) (pt 0 0)
  (static (affect this (cda-pt (count (permanents creature)) 4))))
(card "Test Anthem" (cost {{0}}) (types enchantment) (static (affect (permanents creature) (modify-pt 1 1))))"#
    );
    let mut d = game(&src, vec![side(&["Test Star", "Test Anthem"], &["Test Mute"]), Spec::default()]);
    let s = named(&d, "Test Star").unwrap();
    assert_eq!(pt(&d, s), (2, 5));
    cast(&mut d, P0, "Test Mute", &[obj(s)]);
    assert_eq!(pt(&d, s), (1, 1));
}

// ------------------------------------------------------------------------------------------
// Abilities (layer 6)

/// `lose-ability` takes every instance the creature has then (printed, and granted earlier), and
/// not one granted later.
/// CR: 613.1f, 613.7
#[test]
fn lose_ability_by_timestamp() {
    let src = r#"(card "Test Hawk" (cost {1}) (types creature) (pt 1 1) (keyword flying))
(card "Test Wings" (cost {0}) (types sorcery)
  (spell (target t (permanents creature)) (effect :end-of-turn (affect t (add-ability (keyword flying))))))
(card "Test Clip" (cost {0}) (types sorcery)
  (spell (target t (permanents creature)) (effect :end-of-turn (affect t (lose-ability flying)))))"#;
    let hand = ["Test Wings", "Test Wings", "Test Clip"];
    let mut d = game(src, vec![side(&["Test Hawk"], &hand), Spec::default()]);
    let h = named(&d, "Test Hawk").unwrap();
    cast(&mut d, P0, "Test Wings", &[obj(h)]);
    cast(&mut d, P0, "Test Clip", &[obj(h)]);
    assert!(!d.game.chars(h).unwrap().has("flying"));
    cast(&mut d, P0, "Test Wings", &[obj(h)]);
    assert!(d.game.chars(h).unwrap().has("flying"));
}

/// The mana ability a creature has from "has all activated abilities of lands" is lost with all
/// its abilities by a later effect.
/// CR: 613.1f, 613.7, 305.6
#[test]
fn lost_abilities_include_lent_mana() {
    let src = format!(
        r#"{BEAR}{MUTE}
(card "Test Lender" (cost {{0}}) (types enchantment)
  (static (affect (permanents (and creature (controlled-by you))) (activated-abilities-of (permanents land)))))"#
    );
    let mut d = game(&src, vec![side(&["Test Bear", "Test Lender", "Forest"], &["Test Mute"]), Spec::default()]);
    let b = named(&d, "Test Bear").unwrap();
    assert_eq!(mana_of(&d, b), 1);
    cast(&mut d, P0, "Test Mute", &[obj(b)]);
    assert_eq!(mana_of(&d, b), 0, "it lost that ability");
}

/// A land creature that loses all abilities loses the mana ability of its basic land type.
/// CR: 305.6, 613.1f
#[test]
fn lost_abilities_include_intrinsic_mana() {
    let src = format!(r#"{MUTE}(card "Test Arbor" (types land creature) (subtypes forest dryad) (pt 1 1))"#);
    let mut d = game(&src, vec![side(&["Test Arbor"], &["Test Mute"]), Spec::default()]);
    let b = named(&d, "Test Arbor").unwrap();
    assert_eq!(mana_of(&d, b), 1);
    cast(&mut d, P0, "Test Mute", &[obj(b)]);
    assert_eq!(mana_of(&d, b), 0);
}

/// "Has all activated abilities of …" includes activated abilities that keywords represent: crew.
/// CR: 702.122a, 602.1
#[test]
fn activated_abilities_of_includes_keywords() {
    let src = format!(
        r#"{BEAR}
(card "Test Car" (cost {{2}}) (types artifact) (subtypes vehicle) (pt 3 3) (keyword crew 1))
(card "Test Ooze" (cost {{2}}) (types artifact)
  (static (affect this (activated-abilities-of (permanents (name "Test Car"))))))"#
    );
    let d = game(&src, vec![side(&["Test Bear", "Test Car", "Test Ooze"], &[]), Spec::default()]);
    let can = |n: &str| {
        let o = named(&d, n).unwrap();
        legal(&d).iter().any(|r| matches!(r, Response::Activate { source, .. } if *source == o))
    };
    assert!(can("Test Car"));
    assert!(can("Test Ooze"), "crew is an activated ability");
}

/// `abilities-of :kind triggered` lends only the triggered abilities.
/// CR: 613.1f, 603.1
#[test]
fn abilities_of_kind() {
    let src = r#"(card "Test Model" (cost {1}) (types creature) (pt 1 1) (keyword flying)
  (triggered (attacks _ (is this)) (gain-life you 3)) (activated (cost (tap)) (gain-life you 1)))
(card "Test Mimic" (cost {1}) (types creature) (pt 1 1)
  (static (affect this (abilities-of (permanents (name "Test Model")) :kind triggered))))"#;
    let mut d = game(src, vec![side(&["Test Model", "Test Mimic"], &[]), Spec::default()]);
    let m = named(&d, "Test Mimic").unwrap();
    assert!(!d.game.chars(m).unwrap().has("flying"));
    assert!(!legal(&d).iter().any(|r| matches!(r, Response::Activate { source, .. } if *source == m)));
    attack(&mut d, &[(m, P1)]);
    end_combat(&mut d);
    assert_eq!(d.game.life(P0), 23, "the lent trigger");
}

// ------------------------------------------------------------------------------------------
// Copies (layer 1)

const BECOME: &str = r#"(card "Test One" (cost {0}) (types creature) (pt 1 1))
(card "Test Two" (cost {0}) (types creature) (pt 1 1))
(card "Test Become" (cost {0}) (types sorcery)
  (spell (target t (permanents creature)) (target c (permanents creature))
    (effect :forever (affect t (copy-of c :except (set-base-pt 7 7) (add-subtypes golem))))))
(card "Test Shift" (cost {0}) (types sorcery)
  (spell (target t (permanents creature)) (target c (permanents creature))
    (effect :forever (affect t (copy-of c :except (add-ability (keyword changeling)))))))
(card "Test Same" (cost {0}) (types sorcery)
  (spell (target t (permanents creature)) (target c (permanents creature))
    (effect :forever (affect t (copy-of c)))))
(card "Test Token" (cost {0}) (types sorcery)
  (spell (target t (permanents creature)) (create-token-copy t)))"#;

/// The exceptions of a copy effect are part of the copiable values: a copy of "a copy of Bear,
/// except it's 7/7 and a Golem in addition" is a 7/7 Bear Golem.
/// CR: 707.9b, 707.2
#[test]
fn copy_of_a_copy_keeps_the_exceptions() {
    let src = format!("{BEAR}{BECOME}");
    let bf = ["Test Bear", "Test One", "Test Two"];
    let mut d = game(&src, vec![side(&bf, &["Test Become", "Test Same"]), Spec::default()]);
    let [b, one, two] = bf.map(|n| named(&d, n).unwrap());
    cast(&mut d, P0, "Test Become", &[obj(one), obj(b)]);
    assert_eq!(pt(&d, one), (7, 7));
    cast(&mut d, P0, "Test Same", &[obj(two), obj(one)]);
    let c = d.game.chars(two).unwrap();
    assert_eq!(c.name, "Test Bear");
    assert_eq!(pt(&d, two), (7, 7));
    assert_eq!(c.subtypes, vec!["bear".to_string(), "golem".to_string()]);
}

/// The same for a token copy of the copy.
/// CR: 707.9b, 707.2
#[test]
fn token_copy_of_a_copy_keeps_the_exceptions() {
    let src = format!("{BEAR}{BECOME}");
    let mut d = game(&src, vec![side(&["Test Bear", "Test One"], &["Test Become", "Test Token"]), Spec::default()]);
    let (b, one) = (named(&d, "Test Bear").unwrap(), named(&d, "Test One").unwrap());
    cast(&mut d, P0, "Test Become", &[obj(one), obj(b)]);
    cast(&mut d, P0, "Test Token", &[obj(one)]);
    let t = d.game.view(Audience::Omniscient).battlefield.iter().find(|o| o.token).unwrap().id;
    assert_eq!(d.game.chars(t).unwrap().name, "Test Bear");
    assert_eq!(pt(&d, t), (7, 7));
}

/// "Except it has changeling": a characteristic-defining ability got from the copy effect makes
/// it every creature type.
/// CR: 702.73a, 604.3a, 707.9a
#[test]
fn copy_except_it_has_changeling() {
    let src = format!("{BEAR}{BECOME}");
    let mut d = game(&src, vec![side(&["Test Bear", "Test One"], &["Test Shift"]), Spec::default()]);
    let (b, one) = (named(&d, "Test Bear").unwrap(), named(&d, "Test One").unwrap());
    cast(&mut d, P0, "Test Shift", &[obj(one), obj(b)]);
    assert!(d.game.chars(one).unwrap().has("changeling"));
    assert!(d.game.chars(one).unwrap().subtypes.iter().any(|s| s == "goblin"));
}

// ------------------------------------------------------------------------------------------
// Blocking restrictions and requirements

/// Landwalk reads the lands of the defending player of that creature: attacking the player with a
/// Swamp it can't be blocked, attacking the other it can, whatever its controller and the third
/// player control; a nonbasic land with the type counts; so does a land made a Swamp by an effect.
/// CR: 702.14c, 802.2a
#[test]
fn landwalk_each_defending_player() {
    let src = format!(
        r#"{BEAR}
(card "Test Bog" (types land) (subtypes swamp island))
(card "Test Wader" (cost {{B}}) (types creature) (pt 2 2) (keyword swampwalk))
(card "Test Taint" (cost {{0}}) (types sorcery)
  (spell (target t (permanents land)) (effect :end-of-turn (affect t (set-subtypes swamp)))))"#
    );
    let start = || {
        let d = game(
            &src,
            vec![
                side(&["Test Wader", "Swamp"], &["Test Taint"]),
                side(&["Test Bear", "Test Bog"], &[]),
                side(&["Test Bear", "Forest"], &[]),
            ],
        );
        let w = named(&d, "Test Wader").unwrap();
        (d, w)
    };
    let (mut d, w) = start();
    attack(&mut d, &[(w, P1)]);
    assert_eq!(blocks(&mut d), vec![]);
    let (mut d, w) = start();
    attack(&mut d, &[(w, P2)]);
    assert_eq!(blocks(&mut d), vec![(d.find(P2, "Test Bear", true), w)]);
    let (mut d, w) = start();
    let f = named(&d, "Forest").unwrap();
    cast(&mut d, P0, "Test Taint", &[obj(f)]);
    attack(&mut d, &[(w, P2)]);
    assert_eq!(blocks(&mut d), vec![], "its Forest is a Swamp now");
}

/// A creature with landwalk attacking a planeswalker: the defending player is its controller.
/// Plainswalk and forestwalk read their own type; a lost landwalk doesn't count.
/// CR: 702.14c, 508.5
#[test]
fn landwalk_planeswalker_and_kinds() {
    let src = format!(
        r#"{BEAR}{JACE}
(card "Test Plain" (cost {{W}}) (types creature) (pt 1 1) (keyword plainswalk))
(card "Test Tree" (cost {{G}}) (types creature) (pt 1 1) (keyword forestwalk))
(card "Test Tame" (cost {{0}}) (types sorcery)
  (spell (target t (permanents creature)) (effect :end-of-turn (affect t (lose-ability forestwalk)))))"#
    );
    for tame in [false, true] {
        let mut d = game(
            &src,
            vec![side(&["Test Plain", "Test Tree"], &["Test Tame"]), side(&["Test Bear", "Test Jace", "Forest"], &[])],
        );
        let [p, t, j, b] = ["Test Plain", "Test Tree", "Test Jace", "Test Bear"].map(|n| named(&d, n).unwrap());
        if tame {
            cast(&mut d, P0, "Test Tame", &[obj(t)]);
        }
        to_attackers(&mut d);
        d.answer(Response::AttackPlaneswalker { attacker: t, planeswalker: j });
        d.answer(Response::AttackPlaneswalker { attacker: p, planeswalker: j });
        if declaring(&d) {
            done(&mut d);
        }
        let mut want = vec![(b, p)];
        if tame {
            want.push((b, t));
        }
        want.sort();
        assert_eq!(blocks(&mut d), want, "tamed: {tame}");
    }
}

/// Fear: only artifact creatures and black creatures, as they are at the declaration (a creature
/// made black can, a black one made green can't).
/// CR: 702.36b
#[test]
fn fear_reads_current_characteristics() {
    let src = format!(
        r#"{BEAR}
(card "Test Scare" (cost {{B}}) (types creature) (pt 2 2) (keyword fear))
(card "Test Rat" (cost {{B}}) (types creature) (pt 1 1))
(card "Test Myr" (cost {{1}}) (types artifact creature) (pt 1 1))
(card "Test Soot" (cost {{0}}) (types sorcery)
  (spell (target t (permanents creature)) (target u (permanents creature))
    (effect :end-of-turn (affect t (add-colors black)) (affect u (set-colors green)))))"#
    );
    for soot in [false, true] {
        let mut d =
            game(&src, vec![side(&["Test Scare"], &["Test Soot"]), side(&["Test Bear", "Test Rat", "Test Myr"], &[])]);
        let [s, b, r, m] = ["Test Scare", "Test Bear", "Test Rat", "Test Myr"].map(|n| named(&d, n).unwrap());
        if soot {
            cast(&mut d, P0, "Test Soot", &[obj(b), obj(r)]);
        }
        attack(&mut d, &[(s, P1)]);
        let mut want = if soot { vec![(b, s), (m, s)] } else { vec![(r, s), (m, s)] };
        want.sort();
        assert_eq!(blocks(&mut d), want);
    }
}

/// `can-block-only (has flying)`: it blocks an attacker that gained flying and not one that lost
/// it; without flying itself it can't block the flier either (both restrictions hold).
/// CR: 509.1b
#[test]
fn can_block_only_and_flying() {
    let src = r#"(card "Test Hawk" (cost {1}) (types creature) (pt 1 1) (keyword flying))
(card "Test Ground" (cost {1}) (types creature) (pt 1 1))
(card "Test Cloud" (cost {1}) (types creature) (pt 1 1) (keyword flying)
  (static (affect this (can-block-only (has flying)))))
(card "Test Odd" (cost {1}) (types creature) (pt 1 1) (static (affect this (can-block-only (has flying)))))
(card "Test Swap" (cost {0}) (types sorcery)
  (spell (target t (permanents creature)) (target u (permanents creature))
    (effect :end-of-turn (affect t (lose-ability flying)) (affect u (add-ability (keyword flying))))))"#;
    for swap in [false, true] {
        let mut d = game(
            src,
            vec![side(&["Test Hawk", "Test Ground"], &["Test Swap"]), side(&["Test Cloud", "Test Odd"], &[])],
        );
        let [h, g, c] = ["Test Hawk", "Test Ground", "Test Cloud"].map(|n| named(&d, n).unwrap());
        if swap {
            cast(&mut d, P0, "Test Swap", &[obj(h), obj(g)]);
        }
        attack(&mut d, &[(h, P1), (g, P1)]);
        assert_eq!(blocks(&mut d), vec![(c, if swap { g } else { h })]);
    }
}

const THREE: &str = r#"(card "Test Titan" (cost {5}) (types creature) (pt 5 5) (keyword menace)
  (static (affect this (min-blockers 3))))
(card "Test Menace" (cost {1}) (types creature) (pt 2 2) (keyword menace))
(card "Test Guard" (cost {1}) (types creature) (pt 1 1))
(card "Test Lure" (cost {0}) (types sorcery)
  (spell (target t (permanents creature)) (effect :end-of-turn (affect t (lure)))))
(card "Test Must" (cost {0}) (types sorcery)
  (spell (target t (permanents creature)) (effect :end-of-turn (affect t (must-be-blocked)))))"#;

/// `min-blockers 3` (with menace too: the largest number counts): two able blockers can't block
/// it; with three, none or three. A third player's creatures don't count.
/// CR: 509.1b, 802.4a
#[test]
fn min_blockers_three() {
    for n in [2, 3] {
        let mut d = game(
            THREE,
            vec![
                side(&["Test Titan"], &[]),
                side(&vec!["Test Guard"; n], &[]),
                side(&["Test Guard", "Test Guard"], &[]),
            ],
        );
        let t = named(&d, "Test Titan").unwrap();
        attack(&mut d, &[(t, P1)]);
        let count = if n == 2 { 0 } else { 3 };
        assert_eq!(blocks(&mut d).len(), count, "{n} able blockers");
        for k in 0..count {
            assert_eq!(legal(&d).contains(&Response::Done), k == 0, "{k} blockers declared");
            let (blocker, attacker) = pairs(&d)[0];
            d.answer(Response::Block { blocker, attacker });
        }
        d.pass_until(|g| g.step() == Some(Step::DeclareBlockers) && at_priority(g));
        let v = d.game.view(Audience::Omniscient);
        assert_eq!(v.battlefield.iter().filter(|o| o.blocking == vec![t]).count(), count);
    }
}

/// A requirement isn't obeyed against a restriction: a creature with menace that must be blocked
/// (by all, or if able) needn't be by a lone able blocker; with two able blockers both must.
/// CR: 509.1c, 702.111b
#[test]
fn lure_and_must_be_blocked_with_menace() {
    for spell in ["Test Lure", "Test Must"] {
        for n in [1, 2] {
            let mut d = game(THREE, vec![side(&["Test Menace"], &[spell]), side(&vec!["Test Guard"; n], &[])]);
            let m = named(&d, "Test Menace").unwrap();
            cast(&mut d, P0, spell, &[obj(m)]);
            attack(&mut d, &[(m, P1)]);
            let offered = blocks(&mut d);
            assert_eq!(offered.len(), if n == 1 { 0 } else { 2 }, "{spell} {n}");
            if n == 2 {
                assert!(!legal(&d).contains(&Response::Done), "{spell}: both must block");
            }
        }
    }
}

/// A lure attacker that can't be blocked adds no requirement; with two lure attackers an able
/// blocker must block one of them, either.
/// CR: 509.1c, 509.1b
#[test]
fn lure_twice_and_unblockable() {
    let src = r#"(card "Test Bait" (cost {1}) (types creature) (pt 2 2) (static (affect this (lure))))
(card "Test Ghost" (cost {1}) (types creature) (pt 2 2) (static (affect this (lure) (unblockable))))
(card "Test Guard" (cost {1}) (types creature) (pt 1 1))"#;
    let mut d = game(src, vec![side(&["Test Bait", "Test Bait", "Test Ghost"], &[]), side(&["Test Guard"], &[])]);
    let bait = controlled(&d, P0, "Test Bait");
    let (x, g) = (named(&d, "Test Ghost").unwrap(), named(&d, "Test Guard").unwrap());
    attack(&mut d, &[(bait[0], P1), (bait[1], P1), (x, P1)]);
    let mut want = vec![(g, bait[0]), (g, bait[1])];
    want.sort();
    assert_eq!(blocks(&mut d), want);
    assert!(!legal(&d).contains(&Response::Done), "it must block one");
}

/// `block-additional` adds up, and with 0 or a negative number the creature still blocks one.
/// CR: 509.1a
#[test]
fn block_additional_amounts() {
    for (mods, want) in
        [("(block-additional) (block-additional 1)", 3), ("(block-additional 0)", 1), ("(block-additional (- 0 3))", 1)]
    {
        let src = format!(
            r#"(card "Test Kid" (cost {{1}}) (types creature) (pt 1 1))
(card "Test Many" (cost {{1}}) (types creature) (pt 1 9) (static (affect this {mods})))"#
        );
        let mut d = game(&src, vec![side(&["Test Kid"; 4], &[]), side(&["Test Many"], &[])]);
        let kids = controlled(&d, P0, "Test Kid");
        attack(&mut d, &kids.iter().map(|&k| (k, P1)).collect::<Vec<_>>());
        assert_eq!(blocks(&mut d).len(), 4);
        let mut n = 0;
        while let Some(&(blocker, attacker)) = pairs(&d).first() {
            d.answer(Response::Block { blocker, attacker });
            n += 1;
        }
        assert_eq!(n, want, "{mods}");
    }
}

/// A creature that can block an additional creature may block a creature with menace together with
/// another blocker, and a second creature with menace together with the same one.
/// CR: 509.1a, 509.1b, 702.111b
#[test]
fn block_additional_two_menace_attackers() {
    let src = r#"(card "Test Menace" (cost {1}) (types creature) (pt 2 2) (keyword menace))
(card "Test Many" (cost {1}) (types creature) (pt 1 9) (static (affect this (block-additional 1))))"#;
    let mut d = game(src, vec![side(&["Test Menace", "Test Menace"], &[]), side(&["Test Many", "Test Many"], &[])]);
    let a = controlled(&d, P0, "Test Menace");
    let b = controlled(&d, P1, "Test Many");
    attack(&mut d, &[(a[0], P1), (a[1], P1)]);
    assert_eq!(blocks(&mut d).len(), 4);
    for (blocker, attacker) in [(b[0], a[0]), (b[0], a[1]), (b[1], a[0]), (b[1], a[1])] {
        d.answer(Response::Block { blocker, attacker });
    }
}

/// `block-restriction` with `it`, the attacker: "can't be blocked by creatures with power greater
/// than its power", read for each attacker.
/// CR: 509.1b
#[test]
fn block_restriction_reads_the_attacker() {
    let src = r#"(card "Test Small" (cost {1}) (types creature) (pt 1 1))
(card "Test Large" (cost {1}) (types creature) (pt 3 3))
(card "Test Sneak" (cost {0}) (types enchantment)
  (static (affect (permanents (and creature (controlled-by you))) (block-restriction (not (power > (power it)))))))
(card "Test Mid" (cost {1}) (types creature) (pt 2 2))"#;
    let mut d = game(src, vec![side(&["Test Small", "Test Large", "Test Sneak"], &[]), side(&["Test Mid"], &[])]);
    let [s, l, m] = ["Test Small", "Test Large", "Test Mid"].map(|n| named(&d, n).unwrap());
    attack(&mut d, &[(s, P1), (l, P1)]);
    assert_eq!(blocks(&mut d), vec![(m, l)]);
}

// ------------------------------------------------------------------------------------------
// Attacking restrictions and requirements

const GOAD: &str = r#"(card "Test Bear" (cost {1}{G}) (types creature) (pt 2 2))
(card "Test Jace" (cost {2}) (types planeswalker) (loyalty 5))
(card "Test Goad" (cost {0}) (types sorcery)
  (spell (target t (permanents creature)) (target p (players)) (effect :forever (affect t (goaded p)))))
(card "Test Must" (cost {0}) (types sorcery)
  (spell (target t (permanents creature)) (target p (players)) (effect :forever (affect t (must-attack p)))))
(card "Test Moat" (cost {0}) (types enchantment)
  (static (affect (permanents creature) (attack-tax you (cost (pay-life 2))))))
(card "Test Other" (cost {0}) (types sorcery)
  (spell (target t (permanents creature)) (target p (players))
    (effect :forever (affect t (must-attack-other-than p)))))"#;

/// A goaded creature must attack a player other than its goader; attacking that player's
/// planeswalker isn't attacking a player.
/// CR: 701.15b, 508.1d
#[test]
fn goaded_attacks_a_player_not_a_planeswalker() {
    let mut d = game(GOAD, vec![side(&["Test Bear"], &["Test Goad"]), Spec::default(), side(&["Test Jace"], &[])]);
    let b = named(&d, "Test Bear").unwrap();
    cast(&mut d, P0, "Test Goad", &[obj(b), TargetChoice::Player(P1)]);
    to_attackers(&mut d);
    assert_eq!(attacks_of(&d, b), vec![at(b, P2)]);
    assert!(!legal(&d).contains(&Response::Done));
}

/// Goaded by both opponents it must attack one of the players: that obeys three of the four
/// requirements (it attacks, twice; another player than one goader), a planeswalker only two.
/// CR: 701.15b, 701.15c, 508.1d
#[test]
fn goaded_by_every_opponent() {
    let mut d =
        game(GOAD, vec![side(&["Test Bear"], &["Test Goad", "Test Goad"]), Spec::default(), side(&["Test Jace"], &[])]);
    let b = named(&d, "Test Bear").unwrap();
    cast(&mut d, P0, "Test Goad", &[obj(b), TargetChoice::Player(P1)]);
    cast(&mut d, P0, "Test Goad", &[obj(b), TargetChoice::Player(P2)]);
    to_attackers(&mut d);
    assert!(!legal(&d).contains(&Response::Done));
    assert_eq!(attacks_of(&d, b), vec![at(b, P1), at(b, P2)], "not the planeswalker");
}

/// Goaded by P1 with a cost to attack P2: the cost needn't be paid, but the creature must attack
/// (P1, or P2 paying).
/// CR: 701.15b, 508.1d
#[test]
fn goaded_with_an_attack_tax() {
    let mut d = game(GOAD, vec![side(&["Test Bear"], &["Test Goad"]), Spec::default(), side(&["Test Moat"], &[])]);
    let b = named(&d, "Test Bear").unwrap();
    cast(&mut d, P0, "Test Goad", &[obj(b), TargetChoice::Player(P1)]);
    to_attackers(&mut d);
    assert_eq!(attacks_of(&d, b), vec![at(b, P1), at(b, P2)]);
    assert!(!legal(&d).contains(&Response::Done));
}

/// Two requirements to attack different players: either may be obeyed, the active player chooses.
/// CR: 508.1d
#[test]
fn must_attack_two_players_is_a_choice() {
    let mut d = game(GOAD, vec![side(&["Test Bear"], &["Test Must", "Test Must"]), Spec::default(), Spec::default()]);
    let b = named(&d, "Test Bear").unwrap();
    cast(&mut d, P0, "Test Must", &[obj(b), TargetChoice::Player(P1)]);
    cast(&mut d, P0, "Test Must", &[obj(b), TargetChoice::Player(P2)]);
    to_attackers(&mut d);
    assert_eq!(attacks_of(&d, b), vec![at(b, P1), at(b, P2)]);
    assert!(!legal(&d).contains(&Response::Done));
}

/// Required once to attack P1 and twice to attack P2: the declaration obeys the most requirements.
/// CR: 508.1d
#[test]
fn must_attack_counts_requirements() {
    let hand = ["Test Must", "Test Must", "Test Must"];
    let mut d = game(GOAD, vec![side(&["Test Bear"], &hand), Spec::default(), Spec::default()]);
    let b = named(&d, "Test Bear").unwrap();
    cast(&mut d, P0, "Test Must", &[obj(b), TargetChoice::Player(P1)]);
    cast(&mut d, P0, "Test Must", &[obj(b), TargetChoice::Player(P2)]);
    cast(&mut d, P0, "Test Must", &[obj(b), TargetChoice::Player(P2)]);
    to_attackers(&mut d);
    assert_eq!(attacks_of(&d, b), vec![at(b, P2)], "two requirements, not one");
}

/// Goaded by P1 and required to attack P1: attacking P1 obeys two (attacks, attacks P1), attacking
/// P2 obeys two (attacks, attacks another player): a choice.
/// CR: 508.1d, 701.15b
#[test]
fn must_attack_the_goader_is_a_choice() {
    let mut d = game(GOAD, vec![side(&["Test Bear"], &["Test Must", "Test Goad"]), Spec::default(), Spec::default()]);
    let b = named(&d, "Test Bear").unwrap();
    cast(&mut d, P0, "Test Must", &[obj(b), TargetChoice::Player(P1)]);
    cast(&mut d, P0, "Test Goad", &[obj(b), TargetChoice::Player(P1)]);
    to_attackers(&mut d);
    assert_eq!(attacks_of(&d, b), vec![at(b, P1), at(b, P2)]);
}

/// `must-attack` a player isn't obeyed by attacking their planeswalker, and a cost to attack is
/// never forced.
/// CR: 508.1d
#[test]
fn must_attack_player_not_planeswalker_nor_taxed() {
    let mut d = game(GOAD, vec![side(&["Test Bear"], &["Test Must"]), side(&["Test Jace"], &[]), Spec::default()]);
    let b = named(&d, "Test Bear").unwrap();
    cast(&mut d, P0, "Test Must", &[obj(b), TargetChoice::Player(P1)]);
    to_attackers(&mut d);
    assert_eq!(attacks_of(&d, b), vec![at(b, P1)]);
    let mut d = game(GOAD, vec![side(&["Test Bear"], &["Test Must"]), side(&["Test Moat"], &[]), Spec::default()]);
    let b = named(&d, "Test Bear").unwrap();
    cast(&mut d, P0, "Test Must", &[obj(b), TargetChoice::Player(P1)]);
    to_attackers(&mut d);
    assert!(legal(&d).contains(&Response::Done), "no cost has to be paid");
    assert_eq!(attacks_of(&d, b).len(), 2);
}

/// `attack-tax`: each tax of the attacked player (or of the planeswalker's controller) for each
/// creature attacking them, nothing for the one attacking another player.
/// CR: 508.1h
#[test]
fn attack_tax_adds_up_per_creature_and_player() {
    let mut d = game(
        GOAD,
        vec![side(&["Test Bear"; 3], &[]), side(&["Test Moat", "Test Moat", "Test Jace"], &[]), Spec::default()],
    );
    let bears = controlled(&d, P0, "Test Bear");
    let j = named(&d, "Test Jace").unwrap();
    to_attackers(&mut d);
    d.answer(at(bears[0], P1));
    d.answer(Response::AttackPlaneswalker { attacker: bears[1], planeswalker: j });
    d.answer(at(bears[2], P2));
    if declaring(&d) {
        done(&mut d);
    }
    d.pay(vec![]);
    assert_eq!(d.game.life(P0), 12, "two creatures, two taxes of 2 life");
    end_combat(&mut d);
    assert_eq!((d.game.life(P1), d.game.life(P2)), (18, 18));
}

const COUNTED_TAX: &str = r#"(card "Test Bear" (cost {1}{G}) (types creature) (pt 2 2))
(card "Test Grow" (cost {0}) (types sorcery)
  (spell (target t (permanents creature)) (put-counters t +1/+1 2)))
(card "Test Counted Tax" (cost {0}) (types enchantment)
  (static (affect (permanents (and creature (counters any >= 1)))
    (attack-tax you (cost (mana-x (counters it any)))))))"#;

/// `attack-tax` of `(mana-x Q)`, Q read for the attacker (`it`): a creature with two counters
/// attacking the tax's player costs {2}, paid with mana, nothing else.
/// CR: 508.1h, 508.1i, 508.1j
#[test]
fn attack_tax_of_a_computed_amount_is_mana() {
    let lands = ["Test Bear", "Forest", "Forest", "Forest"];
    let mut d =
        game(COUNTED_TAX, vec![side(&lands, &["Test Grow"]), side(&["Test Counted Tax"], &[]), Spec::default()]);
    let b = named(&d, "Test Bear").unwrap();
    cast(&mut d, P0, "Test Grow", &[obj(b)]);
    to_attackers(&mut d);
    d.answer(at(b, P1));
    if declaring(&d) {
        done(&mut d);
    }
    assert_eq!(d.game.paying(), Some((2, [0; 5])), "{{X}}: X is the attacker's two counters");
    d.pay(vec![]);
    let v = d.game.view(Audience::Omniscient);
    let tapped = v.battlefield.iter().filter(|o| o.tapped && controlled(&d, P0, "Forest").contains(&o.id)).count();
    assert_eq!(tapped, 2, "two of the three Forests");
    end_combat(&mut d);
    assert_eq!(d.game.life(P1), 16);
}

/// Unable to pay the tax, the creature can't attack the tax's player: the payment offers only to
/// cancel (no part to answer), and the declaration is made again; it may attack another player.
/// CR: 508.1, 508.1h, 508.1j, 118.3
#[test]
fn attack_tax_unpaid_attacks_another_player() {
    let mut d = game(
        COUNTED_TAX,
        vec![side(&["Test Bear"], &["Test Grow"]), side(&["Test Counted Tax"], &[]), Spec::default()],
    );
    let b = named(&d, "Test Bear").unwrap();
    cast(&mut d, P0, "Test Grow", &[obj(b)]);
    to_attackers(&mut d);
    d.answer(at(b, P1));
    if declaring(&d) {
        done(&mut d);
    }
    assert_eq!(legal(&d), vec![Response::Cancel], "no mana, and nothing else to pay");
    d.answer(Response::Cancel);
    assert!(declaring(&d), "the declaration is made again");
    d.answer(at(b, P2));
    if declaring(&d) {
        done(&mut d);
    }
    end_combat(&mut d);
    assert_eq!((d.game.life(P1), d.game.life(P2)), (20, 16));
}

/// `cant-attack :unless`: judged for each defending player, their planeswalkers included.
/// CR: 508.1c
#[test]
fn cant_attack_unless_per_defender() {
    let src = format!(
        r#"{JACE}(card "Test Serpent" (cost {{1}}) (types creature) (pt 5 5)
  (static (affect this
    (cant-attack :unless p (>= (count (permanents (and land (subtype island) (controlled-by p)))) 1)))))"#
    );
    let mut d = game(
        &src,
        vec![side(&["Test Serpent", "Island"], &[]), side(&["Test Jace"], &[]), side(&["Island", "Test Jace"], &[])],
    );
    let s = named(&d, "Test Serpent").unwrap();
    let j = d.find(P2, "Test Jace", true);
    to_attackers(&mut d);
    assert_eq!(attacks_of(&d, s), vec![at(s, P2), Response::AttackPlaneswalker { attacker: s, planeswalker: j }]);
}

/// `assign-as-though-unblocked` on a creature attacking a planeswalker: the damage goes to the
/// planeswalker.
/// CR: 510.1b, 510.1c
#[test]
fn assign_as_though_unblocked_planeswalker() {
    let src = format!(
        r#"{BEAR}{JACE}
(card "Test Arm" (cost {{1}}) (types creature) (pt 3 3) (static (affect this (assign-as-though-unblocked))))"#
    );
    let mut d = game(&src, vec![side(&["Test Arm"], &[]), side(&["Test Bear", "Test Jace"], &[])]);
    let [a, b, j] = ["Test Arm", "Test Bear", "Test Jace"].map(|n| named(&d, n).unwrap());
    to_attackers(&mut d);
    d.answer(Response::AttackPlaneswalker { attacker: a, planeswalker: j });
    if declaring(&d) {
        done(&mut d);
    }
    assert_eq!(blocks(&mut d), vec![(b, a)]);
    d.answer(Response::Block { blocker: b, attacker: a });
    d.pass_until(|g| g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::YesNo { .. })));
    assert_eq!(d.decider(), P0);
    d.answer(Response::Bool(true));
    end_combat(&mut d);
    let v = d.game.view(Audience::Omniscient);
    let jace = v.battlefield.iter().find(|o| o.id == j).unwrap();
    assert_eq!(jace.counters, vec![("loyalty".to_string(), 2)]);
    assert_eq!((d.game.life(P1), named(&d, "Test Bear").is_some()), (20, true));
}

// ------------------------------------------------------------------------------------------
// Bushido, toxic

/// Bushido triggers once when the creature becomes blocked, by two creatures too; two instances
/// (printed and granted, the same N) trigger separately. Blocking two attackers is one trigger.
/// CR: 702.45a, 702.45b, 509.3a, 509.3c
#[test]
fn bushido_once_per_instance() {
    let src = r#"(card "Test Samurai" (cost {1}) (types creature) (pt 2 9) (keyword bushido 1)
  (static (affect this (block-additional 1))))
(card "Test Guard" (cost {1}) (types creature) (pt 1 9))
(card "Test Code" (cost {0}) (types enchantment)
  (static (affect (permanents (name "Test Samurai")) (add-ability (keyword bushido 1)))))"#;
    for code in [false, true] {
        let want = if code { (4, 11) } else { (3, 10) };
        let bf: &[&str] = if code { &["Test Samurai", "Test Code"] } else { &["Test Samurai"] };
        let guards: &[&str] = &["Test Guard", "Test Guard"];
        let mut d = game(src, vec![side(bf, &[]), side(guards, &[])]);
        let s = named(&d, "Test Samurai").unwrap();
        attack(&mut d, &[(s, P1)]);
        for (blocker, attacker) in blocks(&mut d) {
            d.answer(Response::Block { blocker, attacker });
        }
        d.pass_until(at_priority);
        assert_eq!(pt(&d, s), want, "becomes blocked by two");
        let mut d = game(src, vec![side(guards, &[]), side(bf, &[])]);
        let s = named(&d, "Test Samurai").unwrap();
        let g = controlled(&d, P0, "Test Guard");
        attack(&mut d, &[(g[0], P1), (g[1], P1)]);
        assert!(to_blockers(&mut d));
        d.answer(Response::Block { blocker: s, attacker: g[0] });
        d.answer(Response::Block { blocker: s, attacker: g[1] });
        if declaring(&d) {
            done(&mut d);
        }
        d.pass_until(at_priority);
        assert_eq!(pt(&d, s), want, "blocks two");
    }
}

/// `toxic-value`: only for combat damage to a player, the damaged one; none for a planeswalker,
/// noncombat damage, or damage prevented. Two values of one creature add up, with infect both give
/// poison, with double strike twice.
/// CR: 702.164b, 702.164c, 120.3g
#[test]
fn toxic_value_cases() {
    let src = format!(
        r#"{JACE}
(card "Test Viper" (cost {{1}}) (types creature) (pt 1 1) (static (affect this (toxic-value 1) (toxic-value 2))))
(card "Test Plague" (cost {{1}}) (types creature) (pt 2 2) (keyword infect) (keyword toxic 1))
(card "Test Twice" (cost {{1}}) (types creature) (pt 1 1) (keyword double-strike) (keyword toxic 2))
(card "Test Pinger" (cost {{1}}) (types creature) (pt 1 1) (keyword toxic 2)
  (activated (cost (tap)) (target p (players)) (damage this 1 p)))
(card "Test Fog" (cost {{0}}) (types enchantment)
  (static (prevent (dealt-damage :to-player (_ you)))))"#
    );
    let bf = ["Test Viper", "Test Viper", "Test Plague", "Test Twice", "Test Pinger"];
    let mut d = game(&src, vec![side(&bf, &[]), side(&["Test Jace"], &[]), Spec::default()]);
    let ping = named(&d, "Test Pinger").unwrap();
    d.activate(ping);
    d.answer(Response::Target(TargetChoice::Player(P1)));
    d.pay(vec![]);
    d.pass_until(at_priority);
    assert_eq!((d.game.life(P1), poison(&d, P1)), (19, 0), "noncombat damage");
    let vipers = controlled(&d, P0, "Test Viper");
    let [p, t, j] = ["Test Plague", "Test Twice", "Test Jace"].map(|n| named(&d, n).unwrap());
    to_attackers(&mut d);
    d.answer(at(vipers[0], P1));
    d.answer(Response::AttackPlaneswalker { attacker: vipers[1], planeswalker: j });
    d.answer(at(p, P2));
    d.answer(at(t, P2));
    if declaring(&d) {
        done(&mut d);
    }
    end_combat(&mut d);
    assert_eq!((d.game.life(P1), poison(&d, P1)), (18, 3));
    assert_eq!((d.game.life(P2), poison(&d, P2)), (18, 2 + 1 + 2 + 2));
    let mut d = game(&src, vec![side(&["Test Viper"], &[]), side(&["Test Fog"], &[])]);
    let v = named(&d, "Test Viper").unwrap();
    attack(&mut d, &[(v, P1)]);
    end_combat(&mut d);
    assert_eq!((d.game.life(P1), poison(&d, P1)), (20, 0), "prevented");
}

/// `cant-have-counters poison` on a player: toxic's poison isn't given, the life is still lost;
/// another player isn't affected.
/// CR: 122.1, 702.164c, 101.2
#[test]
fn cant_have_counters_player_kind() {
    let src = r#"(card "Test Viper" (cost {1}) (types creature) (pt 1 1) (keyword toxic 2))
(card "Test Pure" (cost {0}) (types enchantment) (static (affect you (cant-have-counters poison))))"#;
    let mut d = game(src, vec![side(&["Test Viper"; 2], &[]), side(&["Test Pure"], &[]), Spec::default()]);
    let v = controlled(&d, P0, "Test Viper");
    attack(&mut d, &[(v[0], P1), (v[1], P2)]);
    end_combat(&mut d);
    assert_eq!((d.game.life(P1), poison(&d, P1)), (19, 0));
    assert_eq!((d.game.life(P2), poison(&d, P2)), (19, 2));
}

// ------------------------------------------------------------------------------------------
// Targets

const SHROUD: &str = r#"(card "Test Bear" (cost {1}{G}) (types creature) (pt 2 2))
(card "Test Veil" (cost {1}) (types creature) (pt 2 2) (keyword shroud))
(card "Test Holy" (cost {1}) (types creature) (pt 2 2) (static (affect this (protection (color red)))))
(card "Test Bomb" (cost {R}) (types creature) (pt 1 1)
  (triggered (moves _ (is this) :from battlefield :to graveyard)
    (target t (permanents creature)) (damage this 1 t)))
(card "Test Kill" (cost {0}) (types sorcery)
  (spell (target t (permanents (name "Test Bomb"))) (destroy t)))
(card "Test Zap" (cost {0}) (types instant) (spell (target t (permanents creature)) (damage this 1 t)))"#;

/// Shroud: its own controller can't target it either.
/// CR: 702.18a
#[test]
fn shroud_stops_its_controller() {
    let mut d = game(SHROUD, vec![side(&["Test Veil", "Test Bear"], &["Test Zap"]), Spec::default()]);
    let b = named(&d, "Test Bear").unwrap();
    let z = d.find(P0, "Test Zap", false);
    d.answer(Response::Cast(z));
    assert_eq!(targets(&d), vec![obj(b)]);
}

fn bomb_targets(p1: &[&str]) -> (Driver, Vec<TargetChoice>) {
    let mut d = game(SHROUD, vec![side(&["Test Bomb"], &["Test Kill"]), side(p1, &[])]);
    let bomb = named(&d, "Test Bomb").unwrap();
    d.cast(P0, "Test Kill", &[obj(bomb)], vec![]);
    d.pass_until(|g| {
        at_priority(g) || g.pending().is_some_and(|p| matches!(p.kind, DecisionKind::ChooseTarget { .. }))
    });
    let t = targets(&d);
    (d, t)
}

/// Shroud stops an ability whose source has left the battlefield.
/// CR: 702.18a, 113.7a
#[test]
fn shroud_stops_an_ability_of_a_dead_source() {
    let (d, t) = bomb_targets(&["Test Veil", "Test Bear"]);
    assert_eq!(t, vec![obj(named(&d, "Test Bear").unwrap())]);
}

/// Protection from red stops an ability of a red source that has left the battlefield.
/// CR: 702.16b, 113.7a, 608.2h
#[test]
fn protection_stops_an_ability_of_a_dead_source() {
    let (d, t) = bomb_targets(&["Test Holy", "Test Bear"]);
    assert_eq!(t, vec![obj(named(&d, "Test Bear").unwrap())]);
}

/// `cant-be-targeted-by (controlled-by (opponents))`, three players: both opponents' spells are
/// stopped, its controller's aren't; a spell that targeted it before doesn't resolve.
/// CR: 101.2, 608.2b
#[test]
fn cant_be_targeted_by_opponents() {
    let src = r#"(card "Test Bear" (cost {1}{G}) (types creature) (pt 2 2))
(card "Test Own" (cost {0}) (types instant)
  (spell (effect :end-of-turn
    (affect (permanents (and creature (controlled-by you))) (cant-be-targeted-by (controlled-by (opponents)))))))
(card "Test Zap" (cost {0}) (types instant) (spell (target t (permanents creature)) (damage this 2 t)))"#;
    let mut d = game(
        src,
        vec![side(&[], &["Test Zap"]), side(&["Test Bear"], &["Test Own", "Test Zap"]), side(&[], &["Test Zap"])],
    );
    let b = named(&d, "Test Bear").unwrap();
    d.cast(P0, "Test Zap", &[obj(b)], vec![]);
    d.pass_until(|g| g.pending().is_some_and(|p| p.decider == P1));
    d.cast(P1, "Test Own", &[], vec![]);
    d.pass_until(|g| g.stack_len() == 1 && g.pending().is_some_and(|p| p.decider == P2));
    let z = d.find(P2, "Test Zap", false);
    assert!(!legal(&d).contains(&Response::Cast(z)), "no legal target for an opponent");
    d.pass_until(at_priority);
    assert!(named(&d, "Test Bear").is_some(), "P0's spell had an illegal target");
    d.pass_until(|g| at_priority(g) && g.pending().is_some_and(|p| p.decider == P1));
    cast(&mut d, P1, "Test Zap", &[obj(b)]);
    assert!(named(&d, "Test Bear").is_none(), "its controller may target it");
}

/// `hexproof` on a player, three players: the opponents can't target them, they can; the third
/// player isn't protected.
/// CR: 702.11c
#[test]
fn hexproof_player_three() {
    let src = r#"(card "Test Dome" (cost {0}) (types enchantment) (static (affect you (hexproof))))
(card "Test Sting" (cost {0}) (types instant) (spell (target p (players)) (damage this 1 p)))"#;
    let mut d = game(src, vec![side(&[], &["Test Sting"]), side(&["Test Dome"], &["Test Sting"]), Spec::default()]);
    let z = d.find(P0, "Test Sting", false);
    d.answer(Response::Cast(z));
    assert_eq!(targets(&d), vec![TargetChoice::Player(P0), TargetChoice::Player(P2)]);
    d.answer(Response::Target(TargetChoice::Player(P2)));
    d.pay(vec![]);
    d.pass_until(|g| g.pending().is_some_and(|p| p.decider == P1));
    let z = d.find(P1, "Test Sting", false);
    d.answer(Response::Cast(z));
    assert_eq!(targets(&d).len(), 3);
}

// ------------------------------------------------------------------------------------------
// Costs of spells

/// `optional-cost`: a non-mana part, with `(cast-via NAME)` holding only when paid; a copy of the
/// spell copies that it was paid.
/// CR: 118.8, 601.2b, 707.10
#[test]
fn optional_cost_paid_and_copied() {
    let src = r#"(card "Test Rock" (cost {0}) (types artifact))
(card "Test Boost" (cost {0}) (types sorcery)
  (static :zone stack (affect this
    (optional-cost (cost (sacrifice _ (permanents (and artifact (controlled-by you))))) :as boost)))
  (spell (if (holds this (cast-via boost)) (gain-life you 5) :else (gain-life you 1))))
(card "Test Twin" (cost {0}) (types instant) (spell (target s (spells sorcery)) (copy-spell s)))"#;
    for (rock, pay, life) in [(true, true, 30), (true, false, 22), (false, false, 22)] {
        let bf: &[&str] = if rock { &["Test Rock"] } else { &[] };
        let mut d = game(src, vec![side(bf, &["Test Boost", "Test Twin"]), Spec::default()]);
        let o = d.find(P0, "Test Boost", false);
        d.answer(Response::Cast(o));
        let mut asked = false;
        for _ in 0..10 {
            match d.pending() {
                DecisionKind::ChooseNumber { reason: Reason::OptionalCost(l), .. } => {
                    assert_eq!(l, "boost");
                    asked = true;
                    d.answer(Response::Number(u32::from(pay)));
                }
                DecisionKind::Priority => break,
                DecisionKind::ChooseObject { .. } => {
                    let l = legal(&d);
                    d.answer(l[0].clone());
                }
                _ => {
                    let r = named(&d, "Test Rock").map(Response::Object).into_iter().collect();
                    d.pay(r);
                }
            }
        }
        assert!(asked || !rock);
        assert_eq!(named(&d, "Test Rock").is_some(), rock && !pay);
        let s = d.game.stack_top().unwrap();
        cast(&mut d, P0, "Test Twin", &[obj(s)]);
        assert_eq!(d.game.life(P0), life, "rock {rock} paid {pay}: the spell and its copy");
    }
}

/// An optional cost announced that can't be paid makes the casting illegal: the game returns to
/// before it, the card in hand, and it can be cast without the cost.
/// CR: 601.2b, 601.2h, 734.1
#[test]
fn optional_cost_unpayable_is_rewound() {
    let src = r#"(card "Test Boost" (cost {0}) (types sorcery)
  (static :zone stack (affect this
    (optional-cost (cost (sacrifice _ (permanents (and artifact (controlled-by you))))) :as boost)))
  (spell (if (holds this (cast-via boost)) (gain-life you 5) :else (gain-life you 1))))"#;
    let mut d = game(src, vec![side(&[], &["Test Boost"]), Spec::default()]);
    let before = hand(&d, 0);
    for yes in [1, 0] {
        let o = d.find(P0, "Test Boost", false);
        d.answer(Response::Cast(o));
        for _ in 0..10 {
            if d.pending() == DecisionKind::Priority {
                break;
            }
            let l = legal(&d);
            let r = match d.pending() {
                DecisionKind::ChooseNumber { .. } => l
                    .iter()
                    .find(|r| **r == Response::Number(yes))
                    .or_else(|| l.iter().find(|r| **r == Response::Number(0)))
                    .cloned()
                    .unwrap(),
                _ => l.iter().find(|r| **r == Response::Done).or(l.first()).cloned().expect("not a dead end"),
            };
            d.answer(r);
        }
        if yes == 1 {
            assert_eq!((hand(&d, 0), d.game.stack_len()), (before, 0), "rewound");
        }
    }
    d.pass_until(at_priority);
    assert_eq!((hand(&d, 0), d.game.life(P0)), (before - 1, 21));
}

// ------------------------------------------------------------------------------------------
// Rules for players

/// `cant-gain-life` with a replacement of life gain: nothing is gained, so the replacement does
/// nothing; another player's gain is replaced.
/// CR: 119.7
#[test]
fn cant_gain_life_replacement_does_nothing() {
    let src = r#"(card "Test Curse" (cost {0}) (types enchantment) (static (affect you (cant-gain-life))))
(card "Test Turn" (cost {0}) (types enchantment)
  (static (replace (gains-life p (players)) (instead (draw p 1)))))
(card "Test Heal" (cost {0}) (types sorcery) (spell (for-each p (players) (gain-life p 3))))"#;
    let mut d = game(src, vec![side(&["Test Curse", "Test Turn"], &["Test Heal"]), Spec::default()]);
    let (h0, h1) = (hand(&d, 0), hand(&d, 1));
    cast(&mut d, P0, "Test Heal", &[]);
    assert_eq!((d.game.life(P0), d.game.life(P1)), (20, 20));
    assert_eq!((hand(&d, 0), hand(&d, 1)), (h0 - 1, h1 + 1), "only P1's life gain is replaced");
}

/// `cant-sacrifice-for-costs PRED`: the cost can't be paid with a matching permanent, an effect can
/// still make the player sacrifice it.
/// CR: 118.3, 101.2
#[test]
fn cant_sacrifice_for_costs() {
    let src = r#"(card "Test Bear" (cost {1}{G}) (types creature) (pt 2 2))
(card "Test Angel" (cost {0}) (types enchantment) (static (affect (players) (cant-sacrifice-for-costs creature))))
(card "Test Altar" (cost {0}) (types artifact)
  (activated (cost (sacrifice _ (permanents (and creature (controlled-by you))))) (gain-life you 1)))
(card "Test Edict" (cost {0}) (types sorcery)
  (spell (choose c (permanents (and creature (controlled-by you))) :by you) (sacrifice c)))"#;
    for angel in [false, true] {
        let p1: &[&str] = if angel { &["Test Angel"] } else { &[] };
        let mut d = game(src, vec![side(&["Test Bear", "Test Altar"], &["Test Edict"]), side(p1, &[])]);
        let a = named(&d, "Test Altar").unwrap();
        let can = legal(&d).iter().any(|r| matches!(r, Response::Activate { source, .. } if *source == a));
        assert_eq!(can, !angel);
        cast(&mut d, P0, "Test Edict", &[]);
        assert!(named(&d, "Test Bear").is_none(), "an effect still sacrifices it");
    }
}

/// `extra-land-drops` adds up, for its player only.
/// CR: 305.2, 305.1
#[test]
fn extra_land_drops_add_up() {
    let src = r#"(card "Test Map" (cost {0}) (types artifact) (static (affect you (extra-land-drops 1))))"#;
    let mut d = game(src, vec![side(&["Test Map", "Test Map"], &[]), Spec::default(), Spec::default()]);
    let mut n = 0;
    while let Some(r) = legal(&d).into_iter().find(|r| matches!(r, Response::PlayLand(_))) {
        d.answer(r);
        n += 1;
    }
    assert_eq!(n, 3);
    d.pass_until(|g| g.active_player() == P1 && g.step() == Some(Step::PrecombatMain) && at_priority(g));
    let r = legal(&d).into_iter().find(|r| matches!(r, Response::PlayLand(_))).unwrap();
    d.answer(r);
    assert!(!legal(&d).iter().any(|r| matches!(r, Response::PlayLand(_))), "P1 plays one");
}

/// `untaps-during-others-untap-steps`, three players: it untaps in each other player's untap step.
/// CR: 502.3
#[test]
fn untaps_during_each_other_untap_step() {
    let src = r#"(card "Test Ram" (cost {1}) (types creature) (pt 1 1)
  (static (affect this (untaps-during-others-untap-steps))) (activated (cost (tap)) (gain-life you 1)))"#;
    let mut d = game(src, vec![side(&["Test Ram"], &[]), Spec::default(), Spec::default()]);
    let r = named(&d, "Test Ram").unwrap();
    for turn in 1..=4 {
        d.pass_until(|g| g.turn_number() == turn && at_priority(g) && g.pending().is_some_and(|p| p.decider == P0));
        d.activate(r);
        d.pay(vec![]);
        d.pass_until(at_priority);
    }
    assert_eq!(d.game.life(P0), 24);
}

/// `no-max-hand-size` is its player's only: another player discards to seven.
/// CR: 402.2, 514.1
#[test]
fn no_max_hand_size_one_player() {
    let src = r#"(card "Test Shelf" (cost {0}) (types artifact) (static (affect you (no-max-hand-size))))
(card "Test Draw" (cost {0}) (types sorcery) (spell (for-each p (players) (draw p 5))))"#;
    let mut d = game(src, vec![side(&["Test Shelf"], &["Test Draw"]), Spec::default(), Spec::default()]);
    cast(&mut d, P0, "Test Draw", &[]);
    let before = hand(&d, 0);
    assert!(before > 7);
    d.pass_until(|g| g.turn_number() == 2);
    assert_eq!(hand(&d, 0), before);
    d.pass_until(|g| g.turn_number() == 3);
    assert_eq!(hand(&d, 1), 7);
}

/// `cant-activate :non-mana` leaves mana abilities; without it they can't be activated either, and
/// a player it doesn't affect is untouched.
/// CR: 602.5, 605.1a
#[test]
fn cant_activate_options() {
    for (opt, mana) in [(":non-mana", 1), ("", 0)] {
        let src = format!(
            r#"(card "Test Mill" (cost {{0}}) (types artifact)
  (activated (cost (tap)) (add-mana you {{C}})) (activated (cost (tap)) (gain-life you 1)))
(card "Test Stop" (cost {{0}}) (types enchantment) (static (affect (opponents) (cant-activate {opt}))))"#
        );
        let mut d =
            game(&src, vec![side(&["Test Mill"], &[]), side(&["Test Stop", "Test Mill"], &[]), Spec::default()]);
        let m = d.find(P0, "Test Mill", true);
        assert_eq!(mana_of(&d, m), mana, "{opt}");
        assert!(!legal(&d).iter().any(|r| matches!(r, Response::Activate { .. })));
        let m = d.find(P1, "Test Mill", true);
        d.pass_until(|g| g.pending().is_some_and(|p| p.decider == P1));
        assert_eq!(mana_of(&d, m), 1);
        assert!(legal(&d).iter().any(|r| matches!(r, Response::Activate { source, .. } if *source == m)));
    }
}

const SHIELD: &str = r#"(card "Test Holy" (cost {W}) (types creature) (pt 2 9) (static (affect this (protection (color red)))))
(card "Test Truth" (cost {0}) (types sorcery)
  (spell (effect :end-of-turn (affect (players) (damage-cant-be-prevented)))))
(card "Test Shield" (cost {0}) (types sorcery)
  (spell (effect (:next-time) (prevent (dealt-damage :to-object (_ (name "Test Holy"))) :amount 3))))
(card "Test Sweep" (cost {0}) (types sorcery) (colors red) (spell (for-each c (permanents creature) (damage this 1 c))))
(card "Test Grey" (cost {0}) (types sorcery) (spell (for-each c (permanents creature) (damage this 2 c))))"#;

fn shield(casts: &[&str]) -> Driver {
    let p0 = Spec {
        library: Some(vec!["Test Grey"; 30]),
        ..side(&["Test Holy"], &["Test Shield", "Test Truth", "Test Sweep"])
    };
    let mut d = game(SHIELD, vec![p0, Spec::default()]);
    for c in casts {
        cast(&mut d, P0, c, &[]);
    }
    d
}

fn damage_on(d: &Driver, name: &str) -> u32 {
    let o = named(d, name).unwrap();
    d.game.view(Audience::Omniscient).battlefield.iter().find(|x| x.id == o).unwrap().damage
}

/// `damage-cant-be-prevented` on players: protection and a prevention shield prevent nothing.
/// CR: 615.12, 702.16e
#[test]
fn damage_cant_be_prevented_protection_and_shield() {
    let d = shield(&["Test Sweep"]);
    assert_eq!(damage_on(&d, "Test Holy"), 0, "protection");
    let d = shield(&["Test Shield", "Test Grey", "Test Grey"]);
    assert_eq!(damage_on(&d, "Test Holy"), 1, "the shield prevents 3");
    let d = shield(&["Test Shield", "Test Truth", "Test Sweep", "Test Grey"]);
    assert_eq!(damage_on(&d, "Test Holy"), 3);
}

/// A prevention shield isn't reduced by damage that can't be prevented: it works later.
/// CR: 615.12, 615.7
#[test]
fn unpreventable_damage_keeps_the_shield() {
    let mut d = shield(&["Test Shield"]);
    d.pass_until(|g| g.turn_number() == 3 && g.step() == Some(Step::PrecombatMain) && at_priority(g));
    cast(&mut d, P0, "Test Grey", &[]);
    assert_eq!(damage_on(&d, "Test Holy"), 0, "without unpreventable damage the shield lasts");
    let mut d = shield(&["Test Shield", "Test Truth", "Test Grey"]);
    d.pass_until(|g| g.turn_number() == 3 && g.step() == Some(Step::PrecombatMain) && at_priority(g));
    cast(&mut d, P0, "Test Grey", &[]);
    assert_eq!(damage_on(&d, "Test Holy"), 0, "the shield wasn't reduced");
}

const FAITH: &str = r#"(card "Test Wall" (cost {0}) (types creature) (pt 1 4))
(card "Test Faith" (cost {0}) (types instant)
  (spell (target t (permanents creature))
    (effect (:next-time :this-turn)
      (prevent (dealt-damage :to-object (_ (is t))) :amount 3 :then (put-counters t +1/+1 prevented)))))
(card "Test Ward" (cost {0}) (types instant)
  (spell (target t (permanents creature))
    (effect (:next-time :this-turn) (prevent (dealt-damage :to-object (_ (is t))) :amount 3))))
(card "Test Five" (cost {0}) (types instant) (spell (target t (permanents creature)) (damage this 5 t)))
(card "Test One" (cost {0}) (types instant) (spell (target t (permanents creature)) (damage this 1 t)))"#;

fn faith(season: bool, spells: &[&str]) -> (Driver, ObjectId) {
    let bf: &[&str] = if season { &["Test Wall", "Doubling Season"] } else { &["Test Wall"] };
    let mut d = game(FAITH, vec![side(bf, spells), Spec::default(), Spec::default()]);
    let w = named(&d, "Test Wall").unwrap();
    for s in spells {
        cast(&mut d, P0, s, &[obj(w)]);
    }
    (d, w)
}

fn counters_on(d: &Driver, o: ObjectId) -> u32 {
    let v = d.game.view(Audience::Omniscient);
    v.battlefield.iter().find(|x| x.id == o).unwrap().counters.iter().map(|c| c.1).sum()
}

/// A shield of 3 for a target creature, with an additional effect: of 5 damage it prevents 3 and 2 are
/// dealt, and a +1/+1 counter is put for each 1 prevented (doubled by Doubling Season); used up, it
/// prevents nothing more. Without the additional effect, the same 3.
/// CR: 615.1, 615.5, 615.7, 614.1
#[test]
fn shield_with_an_amount_and_an_additional_effect() {
    let (d, w) = faith(false, &["Test Ward", "Test Five"]);
    assert_eq!(damage_on(&d, "Test Wall"), 2, "3 of 5 prevented");
    assert_eq!(counters_on(&d, w), 0);
    let (d, w) = faith(false, &["Test Faith", "Test Five", "Test One"]);
    assert_eq!((damage_on(&d, "Test Wall"), counters_on(&d, w)), (3, 3), "3 prevented, 3 counters; then 1 dealt");
    let (d, w) = faith(true, &["Test Faith", "Test Five"]);
    assert_eq!((damage_on(&d, "Test Wall"), counters_on(&d, w)), (2, 6), "the counters doubled");
    assert_eq!(pt(&d, w), (7, 10));
}

const CAST: &str = r#"(card "Test Quick" (cost {0}) (types instant) (spell (gain-life you 1)))
(card "Test Slow" (cost {0}) (types creature) (pt 1 1))"#;

/// `cant-cast PRED` on the opponents, three players: both can't cast what matches and can cast the
/// rest; its controller can.
/// CR: 601.3, 101.2
#[test]
fn cant_cast_opponents() {
    let src = format!(
        r#"{CAST}(card "Test Hush" (cost {{0}}) (types enchantment) (static (affect (opponents) (cant-cast instant))))"#
    );
    let both = ["Test Quick", "Test Slow"];
    let mut d = game(&src, vec![side(&[], &both), side(&["Test Hush"], &both), side(&[], &both)]);
    let can = |d: &Driver, p: PlayerId, n: &str| legal(d).contains(&Response::Cast(d.find(p, n, false)));
    assert!(!can(&d, P0, "Test Quick") && can(&d, P0, "Test Slow"));
    d.pass_until(|g| g.pending().is_some_and(|p| p.decider == P1));
    assert!(can(&d, P1, "Test Quick"));
    d.pass_until(|g| g.pending().is_some_and(|p| p.decider == P2));
    assert!(!can(&d, P2, "Test Quick"));
}

/// `flash-for PRED`: its player casts matching spells in another player's turn, others don't, and a
/// nonmatching one isn't castable then.
/// CR: 601.3b, 702.8a
#[test]
fn flash_for_one_player() {
    let src = format!(
        r#"{CAST}(card "Test Rush" (cost {{0}}) (types enchantment) (static (affect you (flash-for creature))))
(card "Test Late" (cost {{0}}) (types artifact))"#
    );
    let hand = ["Test Slow", "Test Late"];
    let mut d = game(&src, vec![Spec::default(), side(&["Test Rush"], &hand), side(&[], &hand)]);
    let can = |d: &Driver, p: PlayerId, n: &str| legal(d).contains(&Response::Cast(d.find(p, n, false)));
    d.pass_until(|g| g.pending().is_some_and(|p| p.decider == P1));
    assert!(can(&d, P1, "Test Slow") && !can(&d, P1, "Test Late"));
    d.pass_until(|g| g.pending().is_some_and(|p| p.decider == P2));
    assert!(!can(&d, P2, "Test Slow"));
}

/// `life-cant-change`: damage is dealt without loss of life (toxic still gives poison), life can't
/// be gained, and life can't be paid.
/// CR: 119.7, 119.8, 120.3a
#[test]
fn life_cant_change_damage_and_costs() {
    let src = r#"(card "Test Fix" (cost {0}) (types enchantment) (static (affect you (life-cant-change))))
(card "Test Viper" (cost {1}) (types creature) (pt 1 1) (keyword toxic 2))
(card "Test Pay" (cost {0}) (types artifact) (activated (cost (pay-life 1)) (gain-life you 5)))
(card "Test Heal" (cost {0}) (types sorcery) (spell (for-each p (players) (gain-life p 3))))"#;
    let mut d =
        game(src, vec![side(&["Test Viper"], &["Test Heal"]), side(&["Test Fix", "Test Pay"], &[]), Spec::default()]);
    cast(&mut d, P0, "Test Heal", &[]);
    assert_eq!([P0, P1, P2].map(|p| d.game.life(p)), [23, 20, 23]);
    let v = named(&d, "Test Viper").unwrap();
    attack(&mut d, &[(v, P1)]);
    end_combat(&mut d);
    assert_eq!((d.game.life(P1), poison(&d, P1)), (20, 2));
    d.pass_until(|g| g.pending().is_some_and(|p| p.decider == P1 && matches!(p.kind, DecisionKind::Priority)));
    assert!(!legal(&d).iter().any(|r| matches!(r, Response::Activate { .. })), "life can't be paid");
}

/// `control` by timestamp, three players: the later of two control effects wins; when it ends, the
/// earlier one applies again.
/// CR: 613.1b, 613.7, 611.2a
#[test]
fn control_by_timestamp() {
    let src = r#"(card "Test Bear" (cost {1}{G}) (types creature) (pt 2 2))
(card "Test Keep" (cost {0}) (types instant)
  (spell (target t (permanents creature)) (effect :forever (affect t (control you)))))
(card "Test Borrow" (cost {0}) (types instant)
  (spell (target t (permanents creature)) (effect :end-of-turn (affect t (control you)))))"#;
    let mut d = game(src, vec![side(&[], &["Test Keep"]), side(&["Test Bear"], &[]), side(&[], &["Test Borrow"])]);
    let b = named(&d, "Test Bear").unwrap();
    cast(&mut d, P0, "Test Keep", &[obj(b)]);
    assert_eq!(d.game.chars(b).unwrap().controller, P0);
    d.pass_until(|g| g.pending().is_some_and(|p| p.decider == P2));
    cast(&mut d, P2, "Test Borrow", &[obj(b)]);
    assert_eq!(d.game.chars(b).unwrap().controller, P2);
    d.pass_until(|g| g.turn_number() == 2);
    assert_eq!(d.game.chars(b).unwrap().controller, P0);
}

/// A phased-out permanent's static abilities don't apply: neither the layer effect nor the rules.
/// CR: 702.26b
#[test]
fn phased_out_statics_dont_apply() {
    let src = r#"(card "Test Bear" (cost {1}{G}) (types creature) (pt 2 2))
(card "Test Lord" (cost {1}) (types creature) (pt 1 1)
  (static (affect (permanents (and creature other)) (modify-pt 1 1) (cant-be-targeted-by any)))
  (static (affect (opponents) (cant-cast any))))
(card "Test Fade" (cost {0}) (types instant) (spell (phase-out (permanents (name "Test Lord")))))
(card "Test Zap" (cost {0}) (types instant) (spell (target t (permanents creature)) (damage this 2 t)))"#;
    let mut d =
        game(src, vec![side(&["Test Lord", "Test Bear"], &["Test Fade"]), side(&[], &["Test Zap"]), Spec::default()]);
    let b = named(&d, "Test Bear").unwrap();
    assert_eq!(pt(&d, b), (3, 3));
    cast(&mut d, P0, "Test Fade", &[]);
    assert_eq!(pt(&d, b), (2, 2));
    d.pass_until(|g| g.pending().is_some_and(|p| p.decider == P1));
    cast(&mut d, P1, "Test Zap", &[obj(b)]);
    assert!(named(&d, "Test Bear").is_none());
}

/// `all-creature-types` then `set-subtypes` (later): only the set creature type; `no-creature-types`
/// keeps the artifact types.
/// CR: 205.1a, 205.3m, 613.7
#[test]
fn creature_types_all_set_none() {
    let src = r#"(card "Test Golem" (cost {3}) (types artifact creature) (subtypes equipment golem) (pt 3 3))
(card "Test All" (cost {0}) (types sorcery)
  (spell (target t (permanents creature)) (effect :forever (affect t (all-creature-types)))))
(card "Test Frog" (cost {0}) (types sorcery)
  (spell (target t (permanents creature)) (effect :forever (affect t (set-subtypes frog)))))
(card "Test None" (cost {0}) (types sorcery)
  (spell (target t (permanents creature)) (effect :forever (affect t (no-creature-types)))))"#;
    let mut d = game(src, vec![side(&["Test Golem"], &["Test All", "Test Frog", "Test None"]), Spec::default()]);
    let g = named(&d, "Test Golem").unwrap();
    let subs = |d: &Driver| d.game.chars(g).unwrap().subtypes.clone();
    cast(&mut d, P0, "Test All", &[obj(g)]);
    assert!(subs(&d).len() > 200 && subs(&d).contains(&"equipment".to_string()));
    cast(&mut d, P0, "Test Frog", &[obj(g)]);
    assert_eq!(subs(&d), vec!["equipment".to_string(), "frog".to_string()]);
    cast(&mut d, P0, "Test None", &[obj(g)]);
    assert_eq!(subs(&d), vec!["equipment".to_string()]);
}

/// `must-attack-other-than` (Kardur): it attacks, and a player other than that one, as goaded but
/// not goaded; a requirement besides a goad by the same player is one more.
/// CR: 508.1d
#[test]
fn must_attack_other_than_a_player() {
    let mut d = game(GOAD, vec![side(&["Test Bear"], &["Test Other"]), Spec::default(), side(&["Test Jace"], &[])]);
    let b = named(&d, "Test Bear").unwrap();
    cast(&mut d, P0, "Test Other", &[obj(b), TargetChoice::Player(P1)]);
    assert!(!d.game.chars(b).is_some_and(|c| c.has("goaded")));
    to_attackers(&mut d);
    assert_eq!(attacks_of(&d, b), vec![at(b, P2)], "a player other than P1, not a planeswalker");
    assert!(!legal(&d).contains(&Response::Done));
}
