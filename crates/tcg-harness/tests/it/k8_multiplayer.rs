//! Multiplayer (800–803): the engine assumes nothing about the number of players. Combat with
//! several defending players, the attack options, and the first turn's draw.

use tcg_harness::{Driver, P0, P1, P2, Spec, scenario, scenario_n};
use tcg_kernel::*;

fn legal(d: &Driver) -> Vec<Response> {
    let mut out = Vec::new();
    d.game.legal(&mut out);
    out
}

/// `Done`, when it's offered (a declaration with nothing left to declare closes by itself).
fn done(d: &mut Driver) {
    if legal(d).contains(&Response::Done) {
        d.answer(Response::Done);
    }
}

fn pending(g: &Game, f: impl Fn(&DecisionKind) -> bool) -> bool {
    g.pending().is_some_and(|p| f(&p.kind))
}

fn to_attackers(d: &mut Driver) {
    d.pass_until(|g| {
        g.active_player() == P0 && pending(g, |k| matches!(k, DecisionKind::Declare(DeclareKind::Attackers)))
    });
}

fn to_blockers(d: &mut Driver) {
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::Declare(DeclareKind::Blockers))));
}

fn life(d: &Driver, p: PlayerId) -> i64 {
    d.game.view(Audience::Omniscient).players[p.0 as usize].life
}

fn attack_targets(d: &Driver) -> Vec<PlayerId> {
    let mut out: Vec<PlayerId> = legal(d)
        .into_iter()
        .filter_map(|r| match r {
            Response::Attack { defender, .. } => Some(defender),
            _ => None,
        })
        .collect();
    out.sort();
    out.dedup();
    out
}

fn three(p0: Vec<&'static str>, p1: Vec<&'static str>, p2: Vec<&'static str>, attack: AttackOption) -> Driver {
    scenario_n(
        vec![
            Spec { battlefield: p0, ..Spec::default() },
            Spec { battlefield: p1, ..Spec::default() },
            Spec { battlefield: p2, ..Spec::default() },
        ],
        Options { attack, ..Options::default() },
    )
}

/// Attack multiple players: each attacker chooses its defending player; each attacked player,
/// in APNAP order, declares blocks only against creatures attacking them; damage goes to the
/// player each creature attacks.
/// CR: 802.2, 802.3, 802.4, 802.4a, 802.4b, 802.5
#[test]
fn each_defending_player_blocks_only_their_attackers() {
    let mut d = three(
        vec!["Runeclaw Bear", "Elite Vanguard"],
        vec!["Siege Mastodon"],
        vec!["Walking Corpse"],
        AttackOption::Multiple,
    );
    let bear = d.find(P0, "Runeclaw Bear", true);
    let vanguard = d.find(P0, "Elite Vanguard", true);
    let mastodon = d.find(P1, "Siege Mastodon", true);
    let corpse = d.find(P2, "Walking Corpse", true);
    to_attackers(&mut d);
    assert_eq!(attack_targets(&d), vec![P1, P2], "802.2: every opponent is a defending player");
    d.answer(Response::Attack { attacker: bear, defender: P1 });
    d.answer(Response::Attack { attacker: vanguard, defender: P2 });
    done(&mut d);
    to_blockers(&mut d);
    assert_eq!(d.decider(), P1, "802.4: the first attacked player in APNAP order declares first");
    let blocks: Vec<Response> = legal(&d).into_iter().filter(|r| matches!(r, Response::Block { .. })).collect();
    assert_eq!(blocks, vec![Response::Block { blocker: mastodon, attacker: bear }], "802.4a");
    d.answer(Response::Block { blocker: mastodon, attacker: bear });
    // With nothing left to declare, P1's declaration closes by itself.
    if d.decider() == P1 {
        done(&mut d);
    }
    assert_eq!(d.decider(), P2, "802.4: then the next attacked player");
    let blocks: Vec<Response> = legal(&d).into_iter().filter(|r| matches!(r, Response::Block { .. })).collect();
    assert_eq!(blocks, vec![Response::Block { blocker: corpse, attacker: vanguard }], "802.4a");
    done(&mut d);
    d.pass_until(|g| g.step() == Some(Step::EndOfCombat));
    assert_eq!(life(&d, P1), 20, "the bear was blocked");
    assert_eq!(life(&d, P2), 18, "the vanguard's damage goes to the player it attacks");
}

/// Attack left: only the opponent seated immediately to the left (the next in turn order);
/// attack right: only the one to the right. With them, there's one defending player.
/// CR: 803.1a, 803.1b, 806.2b
#[test]
fn attack_left_and_attack_right_choose_one_neighbour() {
    let mut d = three(vec!["Runeclaw Bear"], vec![], vec![], AttackOption::Left);
    to_attackers(&mut d);
    assert_eq!(attack_targets(&d), vec![P1]);
    let mut d = three(vec!["Runeclaw Bear"], vec![], vec![], AttackOption::Right);
    to_attackers(&mut d);
    assert_eq!(attack_targets(&d), vec![P2]);
}

/// The rule's own example: a creature with mountainwalk attacking one player can be blocked or
/// not depending only on whether *that* player controls a Mountain.
/// CR: 802.2a, 702.14c
#[test]
fn defending_player_is_the_one_each_creature_attacks() {
    let mut d = three(
        vec!["Glissa's Courier", "Runeclaw Bear"],
        vec!["Mountain", "Siege Mastodon"],
        vec!["Walking Corpse"],
        AttackOption::Multiple,
    );
    let courier = d.find(P0, "Glissa's Courier", true);
    let bear = d.find(P0, "Runeclaw Bear", true);
    let corpse = d.find(P2, "Walking Corpse", true);
    to_attackers(&mut d);
    d.answer(Response::Attack { attacker: bear, defender: P1 });
    d.answer(Response::Attack { attacker: courier, defender: P2 });
    done(&mut d);
    to_blockers(&mut d);
    // P1 controls a Mountain but isn't attacked by the courier; P1 declares first.
    if d.decider() == P1 {
        assert!(
            !legal(&d).iter().any(|r| matches!(r, Response::Block { attacker, .. } if *attacker == courier)),
            "802.4a: P1 can't block a creature attacking P2"
        );
        done(&mut d);
    }
    assert_eq!(d.decider(), P2);
    assert!(
        legal(&d).contains(&Response::Block { blocker: corpse, attacker: courier }),
        "P2 controls no Mountain: mountainwalk doesn't stop P2's block (802.2a)"
    );
}

/// The view says whom each attacker attacks, while the declaration is being made and once it is
/// (a page draws an arrow to that player, and declares by clicking the creature, then the player).
/// CR: 508.1b, 802.2
#[test]
fn the_view_shows_whom_each_attacker_attacks() {
    let mut d = three(
        vec!["Glissa's Courier", "Runeclaw Bear"],
        vec!["Mountain", "Siege Mastodon"],
        vec!["Walking Corpse"],
        AttackOption::Multiple,
    );
    let courier = d.find(P0, "Glissa's Courier", true);
    let bear = d.find(P0, "Runeclaw Bear", true);
    let attacks = |d: &Driver, id: ObjectId| {
        let v = d.game.view(Audience::Omniscient);
        let o =
            v.battlefield.iter().find(|o| o.id == id).unwrap_or_else(|| {
                panic!("{id:?} not in {:?}", v.battlefield.iter().map(|o| o.id).collect::<Vec<_>>())
            });
        (o.attacking, o.attacks, o.attacks_planeswalker)
    };
    to_attackers(&mut d);
    assert_eq!(attacks(&d, bear), (false, None, None));
    d.answer(Response::Attack { attacker: bear, defender: P1 });
    assert_eq!(attacks(&d, bear), (true, Some(P1), None), "while declaring");
    d.answer(Response::Attack { attacker: courier, defender: P2 });
    done(&mut d);
    to_blockers(&mut d);
    assert_eq!(attacks(&d, bear), (true, Some(P1), None), "in combat");
    assert_eq!(attacks(&d, courier), (true, Some(P2), None), "in combat");
}

/// The starting player skips their first draw only in a two-player game.
/// CR: 103.8a, 103.8c
#[test]
fn first_draw_is_skipped_only_with_two_players() {
    let d = scenario(Spec::default(), Spec::default());
    assert_eq!(d.game.view(Audience::Omniscient).players[0].hand.len(), 7, "103.8a: two players");
    let d = three(vec![], vec![], vec![], AttackOption::Multiple);
    assert_eq!(d.game.view(Audience::Omniscient).players[0].hand.len(), 8, "103.8c: three players");
}

// ---------------------------------------------------------------------------------------------
// Leaving the game (800.4)

fn sides(p0: Spec<'static>, p1: Spec<'static>, p2: Spec<'static>) -> Driver {
    scenario_n(vec![p0, p1, p2], Options::default())
}

fn on_battlefield(d: &Driver, id: ObjectId) -> Option<PlayerId> {
    d.game.view(Audience::Omniscient).battlefield.iter().find(|o| o.id == id).map(|o| o.controller)
}

fn main_with_priority(d: &mut Driver) {
    d.pass_until(|g| g.stack_len() == 0 && matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::Priority)));
}

/// A player who leaves takes every object they own with them; the game goes on, and the cards
/// are still counted (they left the game, they didn't vanish).
/// CR: 800.4, 800.4a, 104.3a, 104.5
#[test]
fn a_player_who_leaves_takes_their_objects_and_the_game_goes_on() {
    let mut d = sides(
        Spec { battlefield: vec!["Runeclaw Bear"], ..Spec::default() },
        Spec { battlefield: vec!["Siege Mastodon", "Plains"], ..Spec::default() },
        Spec { battlefield: vec!["Walking Corpse"], ..Spec::default() },
    );
    let cards = d.game.card_count();
    d.game.concede(P1).unwrap();
    assert_eq!(d.game.outcome(), None, "800.4: two players remain");
    let v = d.game.view(Audience::Omniscient);
    assert!(v.players[1].lost);
    assert!(v.players[1].hand.is_empty() && v.players[1].library == 0 && v.players[1].graveyard.is_empty());
    assert!(v.battlefield.iter().all(|o| o.controller != P1), "800.4a: their permanents left the game");
    assert_eq!(v.battlefield.len(), 2, "the others' permanents stay");
    assert_eq!(d.game.card_count(), cards, "cards that left the game are still counted");
    d.game.concede(P2).unwrap();
    assert_eq!(d.game.outcome(), Some(Outcome::Win(P0)), "104.2a: the last player in the game wins");
}

/// The active player leaves: the turn goes on without them, priority goes to the next player,
/// and the next turn is the next player's in turn order (not one seat further).
/// CR: 800.4a, 800.4j, 800.4k
#[test]
fn the_turn_goes_on_without_the_active_player() {
    let mut d = sides(Spec::default(), Spec::default(), Spec::default());
    assert_eq!(d.decider(), P0);
    d.game.concede(P0).unwrap();
    assert_eq!(d.decider(), P1, "800.4a: priority passes to the next player still in the game");
    assert_eq!(d.game.active_player(), P0, "800.4j: the turn goes on without an active player");
    d.pass_until(|g| g.turn_number() == 2);
    assert_eq!(d.game.active_player(), P1, "800.4k: the next turn is the next player's");
    d.pass_until(|g| g.turn_number() == 3);
    assert_eq!(d.game.active_player(), P2);
    d.pass_until(|g| g.turn_number() == 4);
    assert_eq!(d.game.active_player(), P1, "800.4k: P0's turns don't begin");
}

/// The rule's Act of Treason example: the control effect ends when its controller leaves, and
/// the creature reverts to its owner.
/// CR: 800.4a, 800.4b
#[test]
fn control_effects_of_a_player_who_left_end() {
    let mut d = sides(
        Spec { battlefield: vec!["Mountain", "Mountain", "Mountain"], hand: vec!["Act of Treason"], ..Spec::default() },
        Spec::default(),
        Spec { battlefield: vec!["Runeclaw Bear"], ..Spec::default() },
    );
    let bear = d.find(P2, "Runeclaw Bear", true);
    d.cast(P0, "Act of Treason", &[TargetChoice::Object(bear)], vec![]);
    main_with_priority(&mut d);
    assert_eq!(on_battlefield(&d, bear), Some(P0));
    d.game.concede(P0).unwrap();
    assert_eq!(on_battlefield(&d, bear), Some(P2), "800.4a: it reverts to Bianca's control");
}

/// The rule's Mind Control example, both ways: the Aura's owner leaves (it leaves the game and
/// the creature reverts), or the creature's owner leaves (it leaves the game and the Aura goes
/// to the graveyard).
/// CR: 800.4a, 303.4c, 704.5m
#[test]
fn mind_control_when_either_player_leaves() {
    let start = || {
        let mut d = sides(
            Spec { battlefield: vec!["Island"; 5], hand: vec!["Mind Control"], ..Spec::default() },
            Spec { battlefield: vec!["Runeclaw Bear"], ..Spec::default() },
            Spec::default(),
        );
        let bear = d.find(P1, "Runeclaw Bear", true);
        d.cast(P0, "Mind Control", &[TargetChoice::Object(bear)], vec![]);
        main_with_priority(&mut d);
        assert_eq!(on_battlefield(&d, bear), Some(P0));
        (d, bear)
    };
    let (mut d, bear) = start();
    d.game.concede(P0).unwrap();
    assert_eq!(on_battlefield(&d, bear), Some(P1), "Alex leaves: so does Mind Control; the bear reverts");
    let (mut d, bear) = start();
    let gy = d.game.view(Audience::Omniscient).players[0].graveyard.len();
    d.game.concede(P1).unwrap();
    main_with_priority(&mut d);
    assert_eq!(on_battlefield(&d, bear), None, "Bianca leaves: so does her bear");
    assert_eq!(
        d.game.view(Audience::Omniscient).players[0].graveyard.len(),
        gy + 1,
        "Mind Control goes to the graveyard"
    );
}

/// "Until this leaves the battlefield": the exiling permanent leaves the game with its owner, so
/// what it exiled returns.
/// CR: 800.4a, 610.3, 603.6c
#[test]
fn exiled_until_it_leaves_returns_when_its_owner_leaves() {
    let mut d = sides(
        Spec { battlefield: vec!["Plains", "Plains", "Plains"], hand: vec!["Banishing Light"], ..Spec::default() },
        Spec { battlefield: vec!["Siege Mastodon"], ..Spec::default() },
        Spec::default(),
    );
    let mastodon = d.find(P1, "Siege Mastodon", true);
    d.cast(P0, "Banishing Light", &[], vec![]);
    d.pass_until(|g| matches!(g.pending().map(|p| &p.kind), Some(DecisionKind::ChooseTarget { .. })));
    d.answer(Response::Target(TargetChoice::Object(mastodon)));
    main_with_priority(&mut d);
    assert_eq!(on_battlefield(&d, mastodon), None, "exiled");
    d.game.concede(P0).unwrap();
    let back = d.game.view(Audience::Omniscient).battlefield.iter().any(|o| o.controller == P1);
    assert!(back, "610.3: the Mastodon returns under its owner's control");
}

/// A defending player leaves while declaring blocks: the declaration passes to the next attacked
/// player, and no combat damage is assigned to the player who left.
/// CR: 800.4a, 800.4e, 802.4
#[test]
fn a_defending_player_leaves_during_combat() {
    let mut d = three(vec!["Runeclaw Bear", "Elite Vanguard"], vec!["Siege Mastodon"], vec![], AttackOption::Multiple);
    let bear = d.find(P0, "Runeclaw Bear", true);
    let vanguard = d.find(P0, "Elite Vanguard", true);
    to_attackers(&mut d);
    d.answer(Response::Attack { attacker: bear, defender: P1 });
    d.answer(Response::Attack { attacker: vanguard, defender: P2 });
    done(&mut d);
    to_blockers(&mut d);
    assert_eq!(d.decider(), P1);
    d.game.concede(P1).unwrap();
    d.pass_until(|g| g.step() == Some(Step::EndOfCombat));
    assert_eq!(life(&d, P2), 18, "the vanguard's damage still goes to P2");
    assert_eq!(on_battlefield(&d, bear), Some(P0), "the bear's attack on a player who left deals nothing");
}

// ---------------------------------------------------------------------------------------------
// Creatures put onto the battlefield attacking (508.4)

fn to_attacking_choice(d: &mut Driver) {
    d.pass_until(|g| pending(g, |k| matches!(k, DecisionKind::Attacking { .. })));
}

fn among(d: &Driver) -> Vec<TargetChoice> {
    match d.pending() {
        DecisionKind::Attacking { among, .. } => among,
        other => panic!("not an attacking choice: {other:?}"),
    }
}

/// Geist of Saint Traft's Angel enters attacking: its controller chooses which defending player
/// it attacks, not necessarily the one Geist attacks.
/// CR: 508.4, 802.2, 802.3
#[test]
fn a_creature_entering_attacking_chooses_its_defending_player() {
    let mut d = three(vec!["Geist of Saint Traft"], vec![], vec![], AttackOption::Multiple);
    let geist = d.find(P0, "Geist of Saint Traft", true);
    to_attackers(&mut d);
    d.answer(Response::Attack { attacker: geist, defender: P1 });
    done(&mut d);
    to_attacking_choice(&mut d);
    assert_eq!(d.decider(), P0, "508.4: its controller chooses");
    assert_eq!(among(&d), vec![TargetChoice::Player(P1), TargetChoice::Player(P2)]);
    d.answer(Response::Target(TargetChoice::Player(P2)));
    d.pass_until(|g| g.step() == Some(Step::EndOfCombat));
    assert_eq!(life(&d, P1), 18, "Geist's 2 damage to P1");
    assert_eq!(life(&d, P2), 16, "the Angel's 4 damage to P2");
}

/// With two players, a creature entering attacking may attack a planeswalker the defending
/// player controls.
/// CR: 508.4, 506.2, 306.5b
#[test]
fn a_creature_entering_attacking_may_attack_a_planeswalker() {
    let mut d = scenario(
        Spec { battlefield: vec!["Geist of Saint Traft"], ..Spec::default() },
        Spec { battlefield: vec!["Island"; 5], hand: vec!["Jace, Memory Adept"], ..Spec::default() },
    );
    d.pass_until(|g| {
        g.active_player() == P1
            && g.step() == Some(Step::PrecombatMain)
            && pending(g, |k| matches!(k, DecisionKind::Priority))
    });
    d.cast(P1, "Jace, Memory Adept", &[], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let jace = d.find(P1, "Jace, Memory Adept", true);
    let geist = d.find(P0, "Geist of Saint Traft", true);
    to_attackers(&mut d);
    d.answer(Response::Attack { attacker: geist, defender: P1 });
    done(&mut d);
    to_attacking_choice(&mut d);
    assert_eq!(among(&d), vec![TargetChoice::Player(P1), TargetChoice::Object(jace)]);
    d.answer(Response::Target(TargetChoice::Object(jace)));
    d.pass_until(|g| g.step() == Some(Step::EndOfCombat));
    assert_eq!(life(&d, P1), 18, "only Geist's damage reached the player");
    assert_eq!(on_battlefield(&d, jace), None, "4 damage to Jace (loyalty 4): put into the graveyard");
}

/// Myriad: a token attacking each opponent other than the defending player, exiled at end of combat.
/// CR: 702.116a
#[test]
fn myriad_attacks_each_other_opponent() {
    let mut d =
        sides(Spec { battlefield: vec!["Goldlust Triad"], ..Spec::default() }, Spec::default(), Spec::default());
    let triad = d.find(P0, "Goldlust Triad", true);
    to_attackers(&mut d);
    d.answer(Response::Attack { attacker: triad, defender: P1 });
    done(&mut d);
    let mut tokens = 0;
    for _ in 0..60 {
        if d.game.step() == Some(Step::PostcombatMain) {
            break;
        }
        let v = d.game.view(Audience::Omniscient);
        tokens = tokens.max(v.battlefield.iter().filter(|o| o.controller == P0).count());
        let l = legal(&d);
        let r = if l.contains(&Response::Bool(true)) {
            Response::Bool(true)
        } else if l.contains(&Response::Pass) {
            Response::Pass
        } else {
            l[0].clone()
        };
        d.answer(r);
    }
    assert_eq!((life(&d, P1), life(&d, P2)), (16, 16));
    assert!(tokens >= 2, "the copy was there");
    let v = d.game.view(Audience::Omniscient);
    assert_eq!(
        v.battlefield.iter().filter(|o| o.controller == P0).count(),
        3,
        "the Triad and two Treasures: the copy was exiled"
    );
}

/// Gift: the opponent chosen as the cost was paid, and no other, gets it.
/// CR: 702.174a, 702.174e
#[test]
fn gift_goes_to_the_chosen_opponent() {
    let mut d = sides(
        Spec { battlefield: vec!["Plains"; 2], hand: vec!["Dawn's Truce"], ..Spec::default() },
        Spec::default(),
        Spec::default(),
    );
    main_with_priority(&mut d);
    let hand = |d: &Driver, p: PlayerId| d.game.view(Audience::Omniscient).players[p.0 as usize].hand.len();
    let before = (hand(&d, P1), hand(&d, P2));
    let truce = d.find(P0, "Dawn's Truce", false);
    d.answer(Response::Cast(truce));
    for _ in 0..20 {
        if d.game.stack_len() == 0 && matches!(d.pending(), DecisionKind::Priority) {
            break;
        }
        let l = legal(&d);
        let r = if matches!(d.pending(), DecisionKind::ChooseNumber { reason: Reason::OptionalCost(_), max: 2, .. }) {
            Response::Number(2)
        } else if l.contains(&Response::Pass) {
            Response::Pass
        } else {
            l[0].clone()
        };
        d.answer(r);
    }
    assert_eq!((hand(&d, P1), hand(&d, P2)), (before.0, before.1 + 1));
}

/// "You may look at the top card of your library any time": that player sees it, the others don't.
/// CR: 401.5
#[test]
fn looking_at_the_top_card_is_private() {
    let mut d = sides(Spec { battlefield: vec!["Mystic Forge"], ..Spec::default() }, Spec::default(), Spec::default());
    main_with_priority(&mut d);
    let seen = |d: &Driver, by: PlayerId| d.game.view(Audience::Player(by)).players[P0.0 as usize].top.is_some();
    assert!(seen(&d, P0));
    assert!(!seen(&d, P1) && !seen(&d, P2));
}

/// Targeted players choose in turn order, whatever the order they were targeted in.
/// CR: 101.4
#[test]
fn targeted_players_choose_in_turn_order() {
    let two = || Spec { battlefield: vec!["Runeclaw Bear", "Elite Vanguard"], ..Spec::default() };
    let mut d = sides(
        Spec { battlefield: vec!["Priest of Forgotten Gods", "Runeclaw Bear", "Elite Vanguard"], ..Spec::default() },
        two(),
        two(),
    );
    main_with_priority(&mut d);
    let activate = legal(&d).into_iter().find(|r| matches!(r, Response::Activate { .. })).expect("activate");
    d.answer(activate);
    let mut choosers = Vec::new();
    for _ in 0..40 {
        if d.game.stack_len() == 0 && life(&d, P2) == 18 && choosers.len() == 2 {
            break;
        }
        let l = legal(&d);
        let target = |p| Response::Target(TargetChoice::Player(p));
        let r = if l.contains(&target(P2)) {
            target(P2)
        } else if l.contains(&target(P1)) {
            target(P1)
        } else if l.contains(&Response::Done) {
            Response::Done
        } else if l.contains(&Response::Pass) {
            Response::Pass
        } else {
            if d.decider() != P0 {
                choosers.push(d.decider());
            }
            l[0].clone()
        };
        d.answer(r);
    }
    assert_eq!(choosers, vec![P1, P2]);
}

/// Plays to the second main phase answering yes; choices of objects take the first option when `pick` says so,
/// none otherwise. Returns the most permanents P0 had.
fn run_myriad(d: &mut Driver, pick: bool) -> usize {
    let mut most = 0;
    for _ in 0..80 {
        if d.game.step() == Some(Step::PostcombatMain) {
            break;
        }
        let v = d.game.view(Audience::Omniscient);
        most = most.max(v.battlefield.iter().filter(|o| o.controller == P0).count());
        let l = legal(d);
        let r = if l.contains(&Response::Bool(true)) {
            Response::Bool(true)
        } else if l.contains(&Response::Pass) && !(pick && matches!(d.pending(), DecisionKind::ChooseObject { .. })) {
            Response::Pass
        } else {
            l[0].clone()
        };
        d.answer(r);
    }
    most
}

/// Two instances of myriad trigger separately: two copies for the other opponent.
/// CR: 702.116b
#[test]
fn myriad_twice_makes_two_copies() {
    let mut d =
        sides(Spec { battlefield: vec!["Scurry of Squirrels"], ..Spec::default() }, Spec::default(), Spec::default());
    let a = d.find(P0, "Scurry of Squirrels", true);
    to_attackers(&mut d);
    d.answer(Response::Attack { attacker: a, defender: P1 });
    done(&mut d);
    assert_eq!(run_myriad(&mut d, false), 3);
    let v = d.game.view(Audience::Omniscient);
    assert_eq!(v.battlefield.iter().filter(|o| o.controller == P0).count(), 1, "both copies were exiled");
}

/// A copy may attack a planeswalker that opponent controls instead of the player.
/// CR: 702.116a
#[test]
fn myriad_copy_attacks_a_planeswalker() {
    let mut d = sides(
        Spec { battlefield: vec!["Goldlust Triad"], ..Spec::default() },
        Spec::default(),
        Spec { battlefield: vec!["Liliana of the Veil"], ..Spec::default() },
    );
    let a = d.find(P0, "Goldlust Triad", true);
    to_attackers(&mut d);
    d.answer(Response::Attack { attacker: a, defender: P1 });
    done(&mut d);
    let before = life(&d, P2);
    assert_eq!(run_myriad(&mut d, true), 3, "the Triad, its copy and the Treasure for the player it hit");
    assert_eq!(life(&d, P2), before, "the copy attacked the planeswalker");
    let v = d.game.view(Audience::Omniscient);
    assert!(!v.battlefield.iter().any(|o| o.controller == P2), "3 loyalty, 4 damage");
}

/// Melee counts each opponent attacked this combat.
/// CR: 702.121a
#[test]
fn melee_counts_the_opponents_attacked() {
    let mut d = sides(
        Spec { battlefield: vec!["Depthshaker Titan", "Memnite", "Memnite"], ..Spec::default() },
        Spec::default(),
        Spec::default(),
    );
    let first = d.find(P0, "Memnite", true);
    let v = d.game.view(Audience::Omniscient);
    let card = |o: ObjectId| v.battlefield.iter().find(|x| x.id == o).and_then(|x| x.card);
    let ms: Vec<ObjectId> = v.battlefield.iter().filter(|o| o.card == card(first)).map(|o| o.id).collect();
    to_attackers(&mut d);
    d.answer(Response::Attack { attacker: ms[0], defender: P1 });
    d.answer(Response::Attack { attacker: ms[1], defender: P2 });
    done(&mut d);
    run_myriad(&mut d, false);
    assert_eq!((life(&d, P1), life(&d, P2)), (17, 17), "1/1 with +2/+2 each");
}
