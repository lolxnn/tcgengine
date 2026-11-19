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
        Options { attack },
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

/// The starting player skips their first draw only in a two-player game.
/// CR: 103.8a, 103.8c
#[test]
fn first_draw_is_skipped_only_with_two_players() {
    let d = scenario(Spec::default(), Spec::default());
    assert_eq!(d.game.view(Audience::Omniscient).players[0].hand.len(), 7, "103.8a: two players");
    let d = three(vec![], vec![], vec![], AttackOption::Multiple);
    assert_eq!(d.game.view(Audience::Omniscient).players[0].hand.len(), 8, "103.8c: three players");
}
