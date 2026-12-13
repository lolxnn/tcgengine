//! The duplicated-path audit (2026-11-21): a rules event produced by two code paths where one
//! lost a property of the other. Each test is a suspect from the audit, confirmed or refuted.

use tcg_harness::{P0, P1, Spec};
use tcg_kernel::{Audience, DecisionKind, Options, Response};

fn cards(src: &str) -> Vec<tcg_ir::CardDef> {
    let prelude = tcg_lang::load_prelude(&std::fs::read_to_string("../../cards/prelude.card").unwrap()).unwrap();
    tcg_lang::compile_source(src, &prelude).unwrap()
}

fn legal(d: &tcg_harness::Driver) -> Vec<Response> {
    let mut v = Vec::new();
    d.game.legal(&mut v);
    v
}

fn settle(d: &mut tcg_harness::Driver) {
    for _ in 0..40 {
        match d.game.pending().map(|p| p.kind.clone()) {
            Some(DecisionKind::Priority) if d.game.stack_len() > 0 => d.answer(Response::Pass),
            Some(DecisionKind::Priority) | None => break,
            _ => {
                let l = legal(d);
                let r = l.iter().find(|r| matches!(r, Response::Object(_))).cloned().unwrap_or_else(|| l[0].clone());
                d.answer(r);
            }
        }
    }
}

/// S1. 111.1, 614.1c: a token enters the battlefield, so "creatures enter tapped" applies to it.
/// CR: 111.1, 614.1c
#[test]
fn token_gets_enters_replacements() {
    let src = r#"(card "Slow Entry" (cost {0}) (types enchantment)
  (static (replace (enters _ creature) (modify tapped))))
(card "Make Token" (cost {0}) (types sorcery)
  (spell (create-tokens 1 (token "Soldier" (types creature) (subtypes soldier) (pt 1 1)))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Slow Entry"], hand: vec!["Make Token"], ..Spec::default() },
        Spec::default(),
    );
    d.cast(P0, "Make Token", &[], vec![]);
    settle(&mut d);
    let v = d.game.view(Audience::Omniscient);
    let t = v.battlefield.iter().find(|o| o.token).expect("the token");
    assert!(t.tapped, "the token entered tapped");
}

/// S3. 701.26a: only an untapped permanent can be tapped: tapping a tapped creature doesn't
/// make it "become tapped" again.
/// CR: 701.26a
#[test]
fn tapping_a_tapped_permanent_does_nothing() {
    let src = r#"(card "Tap Watcher" (cost {0}) (types enchantment)
  (triggered (becomes-tapped _ creature) (gain-life you 1)))
(card "Tap All" (cost {0}) (types sorcery)
  (spell (for-each c (permanents creature) (tap c))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Tap Watcher", "Runeclaw Bear"], hand: vec!["Tap All", "Tap All"], ..Spec::default() },
        Spec::default(),
    );
    d.cast(P0, "Tap All", &[], vec![]);
    settle(&mut d);
    assert_eq!(d.game.life(P0), 21);
    d.cast(P0, "Tap All", &[], vec![]);
    settle(&mut d);
    assert_eq!(d.game.life(P0), 21, "already tapped: no second 'becomes tapped'");
}

/// S4. 305.6, 602.5: a basic land's mana ability is an activated ability; "can't activate"
/// stops it.
/// CR: 305.6, 602.5
#[test]
fn intrinsic_mana_ability_obeys_cant_activate() {
    let src = r#"(card "Land Lock" (cost {0}) (types enchantment)
  (static (affect (permanents land) (cant-activate))))"#;
    let d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Land Lock", "Mountain"], ..Spec::default() },
        Spec::default(),
    );
    assert!(!legal(&d).iter().any(|r| matches!(r, Response::ActivateMana { .. })), "{:?}", legal(&d));
}

/// S7. 104.2b and "your opponents can't win the game": a player who can't win doesn't, and nobody
/// loses for it.
/// CR: 104.2b
#[test]
fn cant_win_is_obeyed() {
    let src = r#"(card "Angel Lock" (cost {0}) (types enchantment)
  (static (forbid (wins-game (opponents)))))
(card "I Win" (cost {0}) (types sorcery) (spell (win-game you)))"#;
    let sides = vec![
        Spec { hand: vec!["I Win"], ..Spec::default() },
        Spec { battlefield: vec!["Angel Lock"], ..Spec::default() },
        Spec::default(),
    ];
    let mut d = tcg_harness::scenario_with_n(cards(src), sides, Options::default());
    d.cast(P0, "I Win", &[], vec![]);
    settle(&mut d);
    let v = d.game.view(Audience::Omniscient);
    assert!(v.players.iter().all(|p| !p.lost), "P0 can't win, so no one loses");
    let _ = P1;
}

/// S8. 119.8: while a player's life total can't change, a cost that involves paying life can't be
/// paid.
/// CR: 119.8
#[test]
fn life_cost_unpayable_when_life_cant_change() {
    let src = r#"(card "Life Lock" (cost {0}) (types enchantment)
  (static (affect you (life-cant-change))))
(card "Life Engine" (cost {0}) (types artifact)
  (activated (cost (pay-life 2)) (draw you 1)))"#;
    let d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Life Lock", "Life Engine"], ..Spec::default() },
        Spec::default(),
    );
    assert!(!legal(&d).iter().any(|r| matches!(r, Response::Activate { .. })), "{:?}", legal(&d));
}

/// S1. 306.5b, 614.1c: a token copy of a planeswalker enters with its loyalty; "creatures enter
/// with an additional +1/+1 counter" applies to tokens.
/// CR: 306.5b, 614.1c, 111.1
#[test]
fn tokens_enter_like_everything_else() {
    let src = r#"(card "Walker" (cost {0}) (types planeswalker) (loyalty 3))
(card "Copy Walker" (cost {0}) (types sorcery)
  (spell (for-each w (permanents planeswalker) (create-token-copy w))))
(card "Extra Counter" (cost {0}) (types enchantment)
  (static (replace (enters _ creature) (modify (with-counters +1/+1 1)))))
(card "Make Token" (cost {0}) (types sorcery)
  (spell (create-tokens 1 (token "Soldier" (types creature) (subtypes soldier) (pt 1 1)))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Extra Counter"],
            hand: vec!["Walker", "Copy Walker", "Make Token"],
            ..Spec::default()
        },
        Spec::default(),
    );
    d.cast(P0, "Walker", &[], vec![]);
    settle(&mut d);
    d.cast(P0, "Copy Walker", &[], vec![]);
    settle(&mut d);
    d.cast(P0, "Make Token", &[], vec![]);
    settle(&mut d);
    let v = d.game.view(Audience::Omniscient);
    let walker_token = v.battlefield.iter().find(|o| o.token && d.game.chars(o.id).is_some_and(|c| c.name == "Walker"));
    assert!(
        walker_token.is_some_and(|o| o.counters.iter().any(|(k, n)| k == "loyalty" && *n == 3)),
        "the copy survived with 3 loyalty"
    );
    let soldier =
        v.battlefield.iter().find(|o| o.token && d.game.chars(o.id).is_some_and(|c| c.name == "Soldier")).unwrap();
    assert_eq!(d.game.chars(soldier.id).unwrap().power, Some(2), "1/1 plus the counter");
}

/// Firing coverage flagged Shrine of Boundless Growth's upkeep trigger: never fired in 20 games.
#[test]
fn shrine_upkeep_trigger_fires() {
    let mut d = tcg_harness::scenario(
        Spec { battlefield: vec!["Shrine of Boundless Growth"], ..Spec::default() },
        Spec::default(),
    );
    let shrine = d
        .game
        .battlefield()
        .iter()
        .copied()
        .find(|&o| d.game.chars(o).is_some_and(|c| c.name == "Shrine of Boundless Growth"))
        .unwrap();
    let t0 = d.game.view(Audience::Omniscient).turn;
    d.pass_until(|g| g.view(Audience::Omniscient).turn == t0 + 2 && g.step() == Some(tcg_kernel::Step::Draw));
    let v = d.game.view(Audience::Omniscient);
    let counters: u32 =
        v.battlefield.iter().find(|o| o.id == shrine).map_or(0, |o| o.counters.iter().map(|c| c.1).sum());
    assert!(counters >= 1, "an upkeep passed: a charge counter ({counters})");
}

/// Firing coverage flagged Nim Deathmantle's "whenever a nontoken creature is put into your
/// graveyard from the battlefield": never fired in 40 games.
#[test]
fn nim_deathmantle_dies_trigger_fires() {
    let src = r#"(card "Kill All" (cost {0}) (types sorcery) (spell (for-each c (permanents creature) (destroy c))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Nim Deathmantle", "Runeclaw Bear"], hand: vec!["Kill All"], ..Spec::default() },
        Spec::default(),
    );
    d.cast(P0, "Kill All", &[], vec![]);
    let mut asked = false;
    for _ in 0..40 {
        match d.game.pending().map(|p| p.kind.clone()) {
            Some(DecisionKind::Priority) if d.game.stack_len() > 0 => d.answer(Response::Pass),
            Some(DecisionKind::Priority) | None => break,
            Some(k) => {
                asked = true;
                let _ = k;
                let l = legal(&d);
                d.answer(l[0].clone());
            }
        }
    }
    let triggered = d.game.log().iter().any(|e| matches!(e.env.event, tcg_kernel::Event::AbilityTriggered { .. }));
    assert!(triggered, "the Bear died: Nim Deathmantle triggers (asked: {asked})");
}

/// S5. 707.10: a copy of a kicked spell is kicked.
/// CR: 707.10, 702.33d
#[test]
fn copy_of_a_kicked_spell_is_kicked() {
    let src = r#"(card "Kicked Gain" (cost {0}) (types instant) (keyword kicker {0})
  (spell (if (kicked) (gain-life you 5) :else (gain-life you 1))))
(card "Copier" (cost {0}) (types instant)
  (spell (target s (spells)) (copy-spell s)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { hand: vec!["Kicked Gain", "Copier"], ..Spec::default() },
        Spec::default(),
    );
    let gain = d.find(P0, "Kicked Gain", false);
    d.answer(Response::Cast(gain));
    // Kick it; pay; until priority.
    for _ in 0..20 {
        match d.game.pending().map(|p| p.kind.clone()) {
            Some(DecisionKind::Priority) => break,
            _ => {
                let l = legal(&d);
                let r = l.iter().find(|r| matches!(r, Response::Number(1))).cloned().unwrap_or_else(|| l[0].clone());
                d.answer(r);
            }
        }
    }
    let spell = d.game.view(Audience::Omniscient).stack[0].id;
    d.cast(P0, "Copier", &[tcg_kernel::TargetChoice::Object(spell)], vec![]);
    settle(&mut d);
    assert_eq!(d.game.life(P0), 30, "the kicked spell and its kicked copy: 5 + 5");
}

/// S6. 608.2h: a creature with lifelink that dies and then deals damage ("when this dies, it
/// deals 2 damage") still has lifelink as it last existed: its controller gains the life.
/// CR: 608.2h, 120.3f
#[test]
fn damage_from_a_source_that_left_uses_lki() {
    let src = r#"(card "Parting Shot" (cost {0}) (types creature) (pt 1 1) (keyword lifelink)
  (triggered (dies _ (is this)) (target t (players)) (damage this 2 t)))
(card "Kill All" (cost {0}) (types sorcery) (spell (for-each c (permanents creature) (destroy c))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Parting Shot"], hand: vec!["Kill All"], ..Spec::default() },
        Spec::default(),
    );
    d.cast(P0, "Kill All", &[], vec![]);
    for _ in 0..30 {
        match d.game.pending().map(|p| p.kind.clone()) {
            Some(DecisionKind::Priority) if d.game.stack_len() > 0 => d.answer(Response::Pass),
            Some(DecisionKind::Priority) | None => break,
            _ => {
                let l = legal(&d);
                let r = l
                    .iter()
                    .find(|r| matches!(r, Response::Target(tcg_kernel::TargetChoice::Player(P1))))
                    .cloned()
                    .unwrap_or_else(|| l[0].clone());
                d.answer(r);
            }
        }
    }
    assert_eq!(d.game.life(P1), 18);
    assert_eq!(d.game.life(P0), 22, "lifelink as it last existed");
}

/// S9. 305.2: a land played during resolution uses a land play, and additional land plays count.
/// CR: 305.2, 305.4
#[test]
fn land_played_during_resolution_counts_extra_plays() {
    let src = r#"(card "Extra Drop" (cost {0}) (types enchantment) (static (affect you (extra-land-drops 1))))
(card "Land From Hand" (cost {0}) (types sorcery)
  (spell (choose c (cards-in you hand land) :by you) (play-free c)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Extra Drop"],
            hand: vec!["Land From Hand", "Forest", "Island"],
            library: Some(vec!["Plains"; 30]),
            ..Spec::default()
        },
        Spec::default(),
    );
    let forest = d.find(P0, "Forest", false);
    d.answer(Response::PlayLand(forest));
    d.cast(P0, "Land From Hand", &[], vec![]);
    settle(&mut d);
    let lands =
        d.game.battlefield().iter().filter(|&&o| d.game.chars(o).is_some_and(|c| c.is(tcg_ir::CardType::Land))).count();
    assert_eq!(lands, 2, "the Forest, and a second land through the extra land play");
}

/// S2. 614.12, 708.2: replacements of how a permanent enters see what will enter: a manifested
/// land is a face-down 2/2 creature ("creatures enter tapped" applies); a card put onto the
/// battlefield transformed enters as its back face (the back face's "enters tapped" applies).
/// CR: 614.12, 708.2, 701.40, 712.11a
#[test]
fn enters_replacements_see_the_face_that_enters() {
    let src = r#"(card "Slow Creatures" (cost {0}) (types enchantment)
  (static (replace (enters _ creature) (modify tapped))))
(card "Manifest Top" (cost {0}) (types sorcery) (spell (manifest (top-of-library you 1))))
(card "Two Faced Slow" (cost {5}) (types creature) (pt 1 1)
  (back-face "Slow Back" (types artifact) (static (replace (enters _ (is this)) (modify tapped)))))
(card "Raise Turned" (cost {0}) (types sorcery)
  (spell (for-each c (cards-in you graveyard (named-x)) (move c :to battlefield :transformed))))"#;
    let src = src.replace("(named-x)", "creature");
    let mut d = tcg_harness::scenario_with(
        cards(&src),
        Spec {
            battlefield: vec!["Slow Creatures"],
            hand: vec!["Manifest Top", "Raise Turned"],
            graveyard: vec!["Two Faced Slow"],
            library: Some(vec!["Forest"; 30]),
            ..Spec::default()
        },
        Spec::default(),
    );
    d.cast(P0, "Manifest Top", &[], vec![]);
    settle(&mut d);
    d.cast(P0, "Raise Turned", &[], vec![]);
    settle(&mut d);
    let v = d.game.view(Audience::Omniscient);
    let manifested = v
        .battlefield
        .iter()
        .find(|o| d.game.chars(o.id).is_some_and(|c| c.name.is_empty()))
        .expect("the face-down 2/2");
    assert!(manifested.tapped, "a face-down creature: 'creatures enter tapped'");
    let back = v
        .battlefield
        .iter()
        .find(|o| d.game.chars(o.id).is_some_and(|c| c.name == "Slow Back"))
        .expect("entered transformed");
    assert!(back.tapped, "the back face's 'enters tapped'");
}

/// 601.2b: a spell whose targets depend on X ("target creature card with mana value X") is
/// castable when some X would have a target; found by XMage's Postmortem Lunge test (the spell
/// was never offered: targets were checked before X existed).
/// CR: 601.2b, 601.2c
#[test]
fn x_dependent_targets_dont_block_casting() {
    let src = r#"(card "Raise X" (cost {X}) (types sorcery)
  (spell (target c (cards-in you graveyard (and creature (mana-value = x)))) (move c :to battlefield)))"#;
    let d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Swamp", "Swamp"],
            hand: vec!["Raise X"],
            graveyard: vec!["Runeclaw Bear"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let raise = d.find(P0, "Raise X", false);
    assert!(legal(&d).contains(&Response::Cast(raise)), "X = 2 has a target");
    // With no target for any X it could pay, it isn't offered (each attempt would roll back).
    let d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Swamp"],
            hand: vec!["Raise X"],
            graveyard: vec!["Siege Mastodon"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let raise = d.find(P0, "Raise X", false);
    assert!(!legal(&d).contains(&Response::Cast(raise)), "the Mastodon needs X = 5");
}

/// Firing coverage's second run flagged Blood Seeker (a creature entering under an opponent's
/// control), Unruly Mob (another creature you control dies) and Pride Guardian (blocks).
#[test]
fn flagged_triggers_fire() {
    let src = r#"(card "Gift Soldier" (cost {0}) (types sorcery)
  (spell (for-each p (opponents) (create-tokens 1 (token "Soldier" (types creature) (subtypes soldier) (pt 1 1)) :under p))))
(card "Kill Bear" (cost {0}) (types sorcery)
  (spell (for-each c (permanents (and creature (subtype bear))) (destroy c))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Blood Seeker", "Unruly Mob", "Runeclaw Bear", "Runeclaw Bear"],
            hand: vec!["Gift Soldier", "Kill Bear"],
            ..Spec::default()
        },
        Spec { battlefield: vec!["Pride Guardian"], ..Spec::default() },
    );
    let yes = |d: &mut tcg_harness::Driver| {
        for _ in 0..30 {
            match d.game.pending().map(|p| p.kind.clone()) {
                Some(DecisionKind::Priority) if d.game.stack_len() > 0 => d.answer(Response::Pass),
                Some(DecisionKind::Priority) | None => break,
                _ => {
                    let l = legal(d);
                    let r =
                        l.iter().find(|r| matches!(r, Response::Bool(true))).cloned().unwrap_or_else(|| l[0].clone());
                    d.answer(r);
                }
            }
        }
    };
    d.cast(P0, "Gift Soldier", &[], vec![]);
    yes(&mut d);
    assert_eq!(d.game.life(P1), 19, "Blood Seeker: the token entered under the opponent's control");
    d.cast(P0, "Kill Bear", &[], vec![]);
    yes(&mut d);
    let mob = d
        .game
        .battlefield()
        .iter()
        .copied()
        .find(|&o| d.game.chars(o).is_some_and(|c| c.name == "Unruly Mob"))
        .unwrap();
    assert_eq!(d.game.chars(mob).unwrap().power, Some(3), "Unruly Mob: two counters for the two Bears");
}

/// 115.7: changing a spell's target to a new one works for a target that is a player (found by
/// XMage's Spellskite test: a Lightning Bolt aimed at a player wasn't redirected).
/// CR: 115.7
#[test]
fn retarget_from_a_player() {
    let src = r#"(card "Bolt Test" (cost {0}) (types instant) (spell (target t any-target) (damage this 3 t)))
(card "Skite Test" (cost {0}) (types artifact creature) (pt 0 4)
  (activated (cost {0}) (target s (spells)) (retarget s this)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { hand: vec!["Bolt Test"], ..Spec::default() },
        Spec { battlefield: vec!["Skite Test"], ..Spec::default() },
    );
    d.cast(P0, "Bolt Test", &[tcg_kernel::TargetChoice::Player(P1)], vec![]);
    let skite = d
        .game
        .battlefield()
        .iter()
        .copied()
        .find(|&o| d.game.chars(o).is_some_and(|c| c.name == "Skite Test"))
        .unwrap();
    let spell = d.game.view(Audience::Omniscient).stack[0].id;
    d.answer(Response::Pass);
    let act =
        legal(&d).into_iter().find(|r| matches!(r, Response::Activate { source, .. } if *source == skite)).unwrap();
    d.answer(act);
    d.answer(Response::Target(tcg_kernel::TargetChoice::Object(spell)));
    settle(&mut d);
    assert_eq!(d.game.life(P1), 20, "redirected to the creature");
}

/// 603.2c, 608.2h: "the first time each turn" counts earlier damage whose source has since left
/// (a resolved spell): found by XMage's Hercules test.
#[test]
fn first_time_each_turn_counts_departed_sources() {
    let src = r#"(card "First Hurt" (cost {0}) (types creature) (pt 3 3)
  (triggered (dealt-damage :source (_ any) :to-object (_ (is this)) :amount n) :nth 1 (put-counters this +1/+1 n)))
(card "Ping" (cost {0}) (types instant) (spell (for-each c (permanents (and creature (named-x))) (damage this 1 c))))"#;
    let src = src.replace("(named-x)", "(power >= 3)");
    let mut d = tcg_harness::scenario_with(
        cards(&src),
        Spec { battlefield: vec!["First Hurt"], hand: vec!["Ping", "Ping"], ..Spec::default() },
        Spec::default(),
    );
    d.cast(P0, "Ping", &[], vec![]);
    settle(&mut d);
    d.cast(P0, "Ping", &[], vec![]);
    settle(&mut d);
    let h = d
        .game
        .battlefield()
        .iter()
        .copied()
        .find(|&o| d.game.chars(o).is_some_and(|c| c.name == "First Hurt"))
        .unwrap();
    assert_eq!(d.game.chars(h).unwrap().power, Some(4), "one counter: the second damage isn't the first");
}

/// 707.2b: once copied, a copy keeps the copiable values it got; the original transforming
/// later doesn't change it (found by XMage's TwoFacedCardEffectsTest: a Clone of Mayor of
/// Avabruck became Howlpack Alpha).
/// CR: 707.2b, 707.2c
#[test]
fn copy_keeps_its_values() {
    let src = r#"(card "Two Face" (cost {0}) (types creature) (pt 1 1)
  (back-face "Other Face" (types creature) (colors red) (pt 5 5)))
(card "Copy Cat" (cost {0}) (types creature) (pt 0 0)
  (static (replace (enters _ (is this))
    (as-enters (choose c (permanents (and creature (named-x))) :by you) (effect :forever (affect this (copy-of c)))))))
(card "Flip All" (cost {0}) (types sorcery) (spell (for-each c (permanents creature) (transform c))))"#;
    let src = src.replace("(named-x)", "(power = 1)");
    let mut d = tcg_harness::scenario_with(
        cards(&src),
        Spec { battlefield: vec!["Two Face"], hand: vec!["Copy Cat", "Flip All"], ..Spec::default() },
        Spec::default(),
    );
    d.cast(P0, "Copy Cat", &[], vec![]);
    settle(&mut d);
    d.cast(P0, "Flip All", &[], vec![]);
    settle(&mut d);
    let names: Vec<String> =
        d.game.battlefield().iter().filter_map(|&o| d.game.chars(o).map(|c| c.name.clone())).collect();
    assert!(names.contains(&"Other Face".to_string()), "the original transformed: {names:?}");
    assert!(names.contains(&"Two Face".to_string()), "the copy didn't follow: {names:?}");
}

/// 603.3c: a modal triggered ability's controller chooses its mode as it's put on the stack
/// (found by XMage's ModeSelectionTest: SOLDIER Military Program's trigger did nothing).
/// CR: 603.3c, 700.2
#[test]
fn modal_trigger_asks_its_mode() {
    let src = r#"(card "Modal Trigger" (cost {0}) (types enchantment)
  (triggered (step-begins beginning-of-combat :of you)
    (choose-one
      (mode (gain-life you 1))
      (mode (gain-life you 5)))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Modal Trigger"], ..Spec::default() },
        Spec::default(),
    );
    let mut asked = false;
    for _ in 0..30 {
        match d.game.pending().map(|p| p.kind.clone()) {
            Some(DecisionKind::ChooseNumber { reason: tcg_kernel::Reason::Mode, .. }) => {
                asked = true;
                d.answer(Response::Number(2));
            }
            Some(DecisionKind::Priority)
                if d.game.step() == Some(tcg_kernel::Step::BeginningOfCombat) && d.game.stack_len() == 0 && asked =>
            {
                break;
            }
            Some(DecisionKind::Priority) => d.answer(Response::Pass),
            _ => {
                let l = legal(&d);
                d.answer(l[0].clone());
            }
        }
    }
    assert!(asked, "the mode is chosen");
    assert_eq!(d.game.life(P0), 25);
}

/// 700.2, 700.2b: "choose up to one —" (Hullbreaker Horror): a triggered ability may choose no
/// mode, and is then removed from the stack; it can't choose two.
/// CR: 700.2, 700.2b
#[test]
fn up_to_one_mode_may_choose_none() {
    let src = r#"(card "Maybe Trigger" (cost {0}) (types enchantment)
  (triggered (step-begins beginning-of-combat :of you)
    (choose-one :up-to 1
      (mode (gain-life you 1))
      (mode (gain-life you 5)))))"#;
    for (answer, life) in [(0u32, 20), (1, 21), (2, 25)] {
        let mut d = tcg_harness::scenario_with(
            cards(src),
            Spec { battlefield: vec!["Maybe Trigger"], ..Spec::default() },
            Spec::default(),
        );
        let mut asked = false;
        for _ in 0..30 {
            match d.game.pending().map(|p| p.kind.clone()) {
                Some(DecisionKind::ChooseNumber { reason: tcg_kernel::Reason::Mode, .. }) => {
                    let l = legal(&d);
                    assert_eq!(
                        l,
                        vec![Response::Number(0), Response::Number(1), Response::Number(2)],
                        "at most one mode"
                    );
                    asked = true;
                    d.answer(Response::Number(answer));
                    if answer == 0 {
                        assert_eq!(d.game.stack_len(), 0, "no mode: removed from the stack (700.2b)");
                    }
                }
                Some(DecisionKind::Priority)
                    if d.game.step() == Some(tcg_kernel::Step::BeginningOfCombat)
                        && d.game.stack_len() == 0
                        && asked =>
                {
                    break;
                }
                Some(DecisionKind::Priority) => d.answer(Response::Pass),
                _ => {
                    let l = legal(&d);
                    d.answer(l[0].clone());
                }
            }
        }
        assert!(asked, "the mode is chosen");
        assert_eq!(d.game.life(P0), life, "answer {answer}");
    }
}

/// 716.3, 702.85a: a card cast without paying its mana cost by an effect (here cascade) may be
/// cast as its Adventure; the way offered says which face (found by XMage's
/// AdventureCardsTest::test_Cascade_CuriousPair: only the creature could be cast).
/// CR: 716.3, 702.85a, 601.3e
#[test]
fn free_cast_may_be_an_adventure() {
    let src = r#"(card "Big Cascader" (cost {3}) (types sorcery) (keyword cascade) (spell (gain-life you 1)))
(card "Pair" (cost {1}{G}) (types creature) (subtypes human) (pt 1 3)
  (adventure "Treat" (cost {G}) (types sorcery) (subtypes adventure) (spell (gain-life you 7))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Forest", "Forest", "Forest"],
            hand: vec!["Big Cascader"],
            library: Some({
                let mut l = vec!["Forest"; 29];
                l.push("Pair");
                l
            }),
            ..Spec::default()
        },
        Spec::default(),
    );
    let card = d.find(P0, "Big Cascader", false);
    d.answer(Response::Cast(card));
    d.pay(vec![]);
    let mut asked = false;
    for _ in 0..30 {
        match d.game.pending().map(|p| p.kind.clone()) {
            Some(DecisionKind::ChooseObject { .. }) => {
                let r = legal(&d).into_iter().find(|r| matches!(r, Response::Object(_))).unwrap();
                d.answer(r);
            }
            Some(DecisionKind::ChooseNumber { reason: tcg_kernel::Reason::CastingCost, .. }) => {
                let Some(tcg_kernel::DecisionContext::Cast { faces, .. }) = d.game.decision_context() else {
                    panic!("a cast context")
                };
                let i =
                    faces.iter().position(|f| *f == tcg_kernel::CastFace::Adventure).expect("the Adventure is offered");
                asked = true;
                d.answer(Response::Number(i as u32));
            }
            Some(DecisionKind::Priority) if d.game.stack_len() > 0 => d.answer(Response::Pass),
            Some(_) => {
                let r = legal(&d)[0].clone();
                d.answer(r);
            }
            None => break,
        }
        if asked && d.game.stack_len() == 0 {
            break;
        }
    }
    assert!(asked, "the face is chosen");
    assert_eq!(d.game.life(P0), 28, "Treat (7) cast free, then the cascade spell (1)");
    let exile = &d.game.view(Audience::Omniscient).exile;
    assert!(exile.iter().any(|o| d.game.chars(o.id).is_some_and(|c| c.name == "Pair")), "on an adventure in exile");
}

/// 614.1c: a permanent on the battlefield from the start of a scenario has the counters it would
/// have entered with (as a planeswalker has its loyalty, 306.5b); found by XMage's ArgentDaisTest.
/// CR: 614.1c, 122.6
#[test]
fn starting_permanents_have_their_enters_with_counters() {
    let src = r#"(card "Oil Box" (cost {1}) (types artifact)
  (static (replace (enters _ (is this)) (modify (with-counters oil 2)))))"#;
    let d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Oil Box"], ..Spec::default() },
        Spec::default(),
    );
    let v = d.game.view(Audience::Omniscient);
    let o = v.battlefield.iter().find(|o| d.game.chars(o.id).is_some_and(|c| c.name == "Oil Box")).unwrap();
    assert_eq!(o.counters, vec![("oil".to_string(), 2)]);
}

/// 107.3b: cast for an alternative cost of {0} that doesn't include X ("without paying its mana
/// cost", Omniscience), the only legal X is 0. Paying its mana cost, X is chosen as usual.
/// CR: 107.3b, 118.9
#[test]
fn free_alternative_cost_makes_x_zero() {
    let src = r#"(card "Free Cast" (cost {0}) (types enchantment)
  (static (affect you (alternative-cost (in-zone hand) (cost {0})))))
(card "X Burn" (cost {X}{R}) (types sorcery) (spell (for-each p (opponents) (lose-life p x))))"#;
    for free in [true, false] {
        let mut d = tcg_harness::scenario_with(
            cards(src),
            Spec {
                battlefield: vec!["Free Cast", "Mountain", "Mountain", "Mountain"],
                hand: vec!["X Burn"],
                ..Spec::default()
            },
            Spec::default(),
        );
        let card = d.find(P0, "X Burn", false);
        d.answer(Response::Cast(card));
        let mut max_x = None;
        for _ in 0..10 {
            match d.game.pending().map(|p| p.kind.clone()) {
                Some(DecisionKind::ChooseNumber { reason: tcg_kernel::Reason::CastingCost, .. }) => {
                    let Some(tcg_kernel::DecisionContext::Cast { ways, .. }) = d.game.decision_context() else {
                        panic!()
                    };
                    let i = ways.iter().position(|w| w.0.is_some() == free).unwrap();
                    d.answer(Response::Number(i as u32));
                }
                Some(DecisionKind::ChooseNumber { reason: tcg_kernel::Reason::ChooseX, max, .. }) => {
                    max_x = Some(max);
                    break;
                }
                Some(DecisionKind::ManaAbilities | DecisionKind::Pay { .. } | DecisionKind::Priority) | None => break,
                Some(k) => panic!("unexpected {k:?}"),
            }
        }
        if free {
            assert!(max_x.is_none_or(|m| m == 0), "free: X must be 0, offered up to {max_x:?}");
        } else {
            assert!(max_x.is_some_and(|m| m >= 2), "paid: X up to what the mana allows, got {max_x:?}");
        }
    }
}

/// Cast `card` (by name, from P0's hand) choosing the way of casting whose face is `face`, with
/// `target` for its first target if any; pay; resolve it.
fn cast_as(d: &mut tcg_harness::Driver, card: &str, face: tcg_kernel::CastFace, target: Option<tcg_kernel::ObjectId>) {
    let o = d.find(P0, card, false);
    d.answer(Response::Cast(o));
    for _ in 0..50 {
        match d.pending() {
            DecisionKind::ChooseNumber { reason: tcg_kernel::Reason::CastingCost, .. } => {
                let Some(tcg_kernel::DecisionContext::Cast { faces, .. }) = d.game.decision_context() else { panic!() };
                let i = faces.iter().position(|f| *f == face).expect("that way of casting");
                d.answer(Response::Number(i as u32));
            }
            DecisionKind::ChooseTarget { .. } => {
                d.answer(Response::Target(tcg_kernel::TargetChoice::Object(target.expect("a target"))))
            }
            DecisionKind::ManaAbilities | DecisionKind::Pay { .. } => d.pay(vec![]),
            DecisionKind::Priority if d.game.stack_len() > 0 => d.answer(Response::Pass),
            DecisionKind::Priority => return,
            // 603.3b: the order of simultaneous triggers.
            DecisionKind::ChooseNumber { reason: tcg_kernel::Reason::TriggerOrder { .. }, min, .. } => {
                d.answer(Response::Number(min))
            }
            k => panic!("unexpected {k:?}"),
        }
    }
}

/// 719: a prototype card cast prototyped is a spell and then a permanent with the prototype's
/// mana cost, power and toughness, colored by that cost (719.3b); a copy of it is prototyped too
/// (719.3d); anywhere else it has its normal characteristics (719.4). Cast normally, it is the
/// normal card.
/// CR: 719.2, 719.3, 719.3b, 719.3d, 719.4, 702.160a
#[test]
fn prototype_cards() {
    const RED: u8 = 1 << 3;
    let mut d = tcg_harness::scenario_with(
        Vec::new(),
        Spec {
            battlefield: [["Mountain"; 3].as_slice(), &["Island"; 4], &["Swamp"; 3]].concat(),
            hand: vec!["Blitz Automaton", "Clone", "Murder"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let o = d.find(P0, "Blitz Automaton", false);
    let c = d.game.chars(o).unwrap();
    assert_eq!((c.power, c.toughness, c.colors), (Some(6), Some(4), 0), "in hand: the normal card");
    cast_as(&mut d, "Blitz Automaton", tcg_kernel::CastFace::Prototype, None);
    let blitz = d.find(P0, "Blitz Automaton", true);
    let c = d.game.chars(blitz).unwrap();
    assert_eq!((c.power, c.toughness, c.colors), (Some(3), Some(2), RED), "prototyped: a red 3/2");
    assert_eq!(c.mana_cost.map(|m| m.mana_value()), Some(3));
    assert!(c.has("haste"), "its abilities are the card's (719.5)");
    // 719.3d: Clone copying it is a red 3/2 too.
    let o = d.find(P0, "Clone", false);
    d.answer(Response::Cast(o));
    for _ in 0..50 {
        match d.pending() {
            DecisionKind::ManaAbilities | DecisionKind::Pay { .. } => d.pay(vec![]),
            DecisionKind::YesNo { .. } => d.answer(Response::Bool(true)),
            DecisionKind::ChooseObject { .. } => d.answer(Response::Object(blitz)),
            DecisionKind::Priority if d.game.stack_len() > 0 => d.answer(Response::Pass),
            DecisionKind::Priority => break,
            k => panic!("unexpected {k:?}"),
        }
    }
    let clone = d.find(P0, "Clone", true);
    let c = d.game.chars(clone).unwrap();
    assert_eq!((c.name.as_str(), c.power, c.toughness, c.colors), ("Blitz Automaton", Some(3), Some(2), RED));
    // 719.4: in the graveyard it is the normal card again.
    cast_as(&mut d, "Murder", tcg_kernel::CastFace::Front, Some(blitz));
    let g = &d.game.view(Audience::Omniscient).players[0].graveyard;
    let dead = g.iter().find(|x| d.game.chars(x.id).is_some_and(|c| c.name == "Blitz Automaton")).expect("it died");
    let c = d.game.chars(dead.id).unwrap();
    assert_eq!((c.power, c.toughness, c.colors), (Some(6), Some(4), 0), "in the graveyard: the normal card");
}

/// 719.3c: a copy of a prototyped spell is a prototyped spell (707.10g: likewise a copy of a
/// spell with its back face up has its back face up). Before, the copy had the normal card's
/// characteristics.
/// CR: 719.3c, 707.10g
#[test]
fn copy_of_a_prototyped_spell_is_prototyped() {
    let src = r#"(card "Spell Copier" (cost {0}) (types instant)
  (spell (target t (spells creature)) (copy-spell t)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Mountain"; 3], hand: vec!["Blitz Automaton", "Spell Copier"], ..Spec::default() },
        Spec::default(),
    );
    let o = d.find(P0, "Blitz Automaton", false);
    d.answer(Response::Cast(o));
    loop {
        match d.pending() {
            DecisionKind::ChooseNumber { reason: tcg_kernel::Reason::CastingCost, .. } => {
                let Some(tcg_kernel::DecisionContext::Cast { faces, .. }) = d.game.decision_context() else { panic!() };
                let i = faces.iter().position(|f| *f == tcg_kernel::CastFace::Prototype).unwrap();
                d.answer(Response::Number(i as u32));
            }
            DecisionKind::ManaAbilities | DecisionKind::Pay { .. } => d.pay(vec![]),
            DecisionKind::Priority => break,
            k => panic!("unexpected {k:?}"),
        }
    }
    let spell = d.game.view(Audience::Omniscient).stack.last().unwrap().id;
    let copier = d.find(P0, "Spell Copier", false);
    d.answer(Response::Cast(copier));
    for _ in 0..40 {
        match d.pending() {
            DecisionKind::ChooseTarget { .. } => d.answer(Response::Target(tcg_kernel::TargetChoice::Object(spell))),
            DecisionKind::ManaAbilities | DecisionKind::Pay { .. } => d.pay(vec![]),
            DecisionKind::Priority if d.game.stack_len() > 0 => d.answer(Response::Pass),
            DecisionKind::Priority => break,
            _ => {
                let l = legal(&d);
                d.answer(l[0].clone());
            }
        }
    }
    let v = d.game.view(Audience::Omniscient);
    let blitzes: Vec<(Option<i32>, Option<i32>, u8)> = v
        .battlefield
        .iter()
        .filter_map(|o| d.game.chars(o.id).filter(|c| c.name == "Blitz Automaton"))
        .map(|c| (c.power, c.toughness, c.colors))
        .collect();
    assert_eq!(blitzes, vec![(Some(3), Some(2), 1 << 3); 2], "the original and the copy, both prototyped");
}

/// 723.3: a permanent that enters prepared gets the designation, and its controller a copy of its
/// prepare spell in exile, castable while it stays prepared; casting it unprepares the permanent
/// (601.2i); the copy is a copy of a card (it ceases to exist off the stack once used, 704.5e),
/// and one whose permanent left ceases to exist (723.3c).
/// CR: 723.2, 723.3a, 723.3b, 723.3c, 723.4
#[test]
fn prepare_spells() {
    let src = r#"(card "Prep Bear" (cost {1}{R}) (types creature) (subtypes bear) (pt 2 2)
  (static (replace (enters _ (is this)) (modify prepared)))
  (prepare-spell "Bear Gift" (cost {R}) (types sorcery) (spell (gain-life you 3))))
(card "Unprep" (cost {0}) (types instant) (spell (target t (permanents creature)) (unprepare t)))
(card "Prep Again" (cost {0}) (types instant) (spell (target t (permanents creature)) (prepare t)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Mountain"; 4], hand: vec!["Prep Bear", "Unprep", "Prep Again"], ..Spec::default() },
        Spec::default(),
    );
    let exile_named = |d: &tcg_harness::Driver, n: &str| {
        d.game
            .view(Audience::Omniscient)
            .exile
            .iter()
            .filter(|o| d.game.chars(o.id).is_some_and(|c| c.name == n))
            .map(|o| o.id)
            .collect::<Vec<_>>()
    };
    cast_as(&mut d, "Prep Bear", tcg_kernel::CastFace::Front, None);
    let bear = d.find(P0, "Prep Bear", true);
    let copies = exile_named(&d, "Bear Gift");
    assert_eq!(copies.len(), 1, "a copy of its prepare spell in exile");
    let mut legal = Vec::new();
    d.game.legal(&mut legal);
    assert!(legal.contains(&Response::Cast(copies[0])), "castable by the prepared permanent's controller");
    // Casting it: the permanent is unprepared, the spell resolves (3 life), the copy is gone.
    d.answer(Response::Cast(copies[0]));
    for _ in 0..30 {
        match d.pending() {
            DecisionKind::ManaAbilities | DecisionKind::Pay { .. } => d.pay(vec![]),
            DecisionKind::Priority if d.game.stack_len() > 0 => d.answer(Response::Pass),
            DecisionKind::Priority => break,
            k => panic!("unexpected {k:?}"),
        }
    }
    assert_eq!(d.game.life(P0), 23);
    assert!(exile_named(&d, "Bear Gift").is_empty());
    let g = &d.game.view(Audience::Omniscient).players[0].graveyard;
    assert!(!g.iter().any(|o| d.game.chars(o.id).is_some_and(|c| c.name == "Bear Gift")), "a copy ceases to exist");
    // Prepared again by an effect: a new copy; unprepared: the copy ceases to exist.
    cast_as(&mut d, "Prep Again", tcg_kernel::CastFace::Front, Some(bear));
    assert_eq!(exile_named(&d, "Bear Gift").len(), 1, "prepared again");
    cast_as(&mut d, "Unprep", tcg_kernel::CastFace::Front, Some(bear));
    assert!(exile_named(&d, "Bear Gift").is_empty(), "unprepared: the copy is gone");
    // 723.4: the card itself is only the creature, in every zone.
    let c = d.game.chars(bear).unwrap();
    assert_eq!(c.name, "Prep Bear");
}

/// 702.88a Rebound: cast from hand, the spell is exiled as it resolves; at its controller's next
/// upkeep they may cast it from exile without paying its mana cost; cast that way (not from hand)
/// it goes to the graveyard. Built on (cast-from hand) and `:resolves` (608.2n).
/// CR: 702.88a, 601.2a, 608.2n
#[test]
fn rebound() {
    let src = r#"(card "Rebounder" (cost {U}) (types instant) (spell (gain-life you 2)) (keyword rebound))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Island"], hand: vec!["Rebounder"], ..Spec::default() },
        Spec::default(),
    );
    cast_as(&mut d, "Rebounder", tcg_kernel::CastFace::Front, None);
    assert_eq!(d.game.life(P0), 22);
    let in_zone = |d: &tcg_harness::Driver, graveyard: bool| {
        let v = d.game.view(Audience::Omniscient);
        let list = if graveyard { v.players[0].graveyard.clone() } else { v.exile.clone() };
        list.iter().any(|o| d.game.chars(o.id).is_some_and(|c| c.name == "Rebounder"))
    };
    assert!(in_zone(&d, false) && !in_zone(&d, true), "exiled as it resolved");
    // Next upkeep: the trigger offers the free cast.
    let mut cast_again = false;
    for _ in 0..400 {
        match d.pending() {
            DecisionKind::YesNo { .. } => {
                cast_again = true;
                d.answer(Response::Bool(true));
            }
            DecisionKind::Priority if cast_again && d.game.stack_len() == 0 => break,
            DecisionKind::Priority => d.answer(Response::Pass),
            _ => {
                let l = legal(&d);
                d.answer(l[0].clone());
            }
        }
    }
    assert!(cast_again, "offered at the next upkeep");
    assert_eq!(d.game.life(P0), 24, "cast again for free");
    assert!(in_zone(&d, true) && !in_zone(&d, false), "cast from exile: no rebound, to the graveyard");
}

/// 719.3d: a token copy of a prototyped permanent has the prototype's characteristics (a doubt
/// from the Skitterbeam Battalion conversion).
/// CR: 719.3d, 707.2
#[test]
fn token_copy_of_a_prototyped_permanent() {
    let src = r#"(card "Token Copier" (cost {0}) (types instant)
  (spell (target t (permanents creature)) (create-token-copy t)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Mountain"; 3], hand: vec!["Blitz Automaton", "Token Copier"], ..Spec::default() },
        Spec::default(),
    );
    cast_as(&mut d, "Blitz Automaton", tcg_kernel::CastFace::Prototype, None);
    let blitz = d.find(P0, "Blitz Automaton", true);
    cast_as(&mut d, "Token Copier", tcg_kernel::CastFace::Front, Some(blitz));
    let v = d.game.view(Audience::Omniscient);
    let pts: Vec<(Option<i32>, Option<i32>, bool)> = v
        .battlefield
        .iter()
        .filter_map(|o| {
            d.game.chars(o.id).filter(|c| c.name == "Blitz Automaton").map(|c| (c.power, c.toughness, o.token))
        })
        .collect();
    assert_eq!(pts.len(), 2);
    assert!(pts.iter().all(|p| (p.0, p.1) == (Some(3), Some(2))), "both 3/2: {pts:?}");
}

/// 303.4f: an Aura put onto the battlefield by an effect (not resolving as an Aura spell) is
/// attached to what its player chooses as it enters; 303.4g: with nothing it could enchant it
/// stays in its zone, and its "enters" trigger never fires (found by XMage's AttachmentTest:
/// Replenish returned Divine Favor with no creature around and it gained 3 life).
/// CR: 303.4f, 303.4g
#[test]
fn aura_entering_without_being_cast() {
    let src = r#"(card "Test Favor" (cost {W}) (types enchantment) (subtypes aura)
  (enchant creature)
  (triggered (enters _ (is this)) (gain-life you 3)))
(card "Return Enchantments" (cost {0}) (types sorcery)
  (spell (move (cards-in you graveyard enchantment) :to battlefield)))"#;
    for creature in [false, true] {
        let battlefield = if creature { vec!["Runeclaw Bear"] } else { Vec::new() };
        let mut d = tcg_harness::scenario_with(
            cards(src),
            Spec { battlefield, hand: vec!["Return Enchantments"], graveyard: vec!["Test Favor"], ..Spec::default() },
            Spec::default(),
        );
        let o = d.find(P0, "Return Enchantments", false);
        d.answer(Response::Cast(o));
        let mut chose = false;
        for _ in 0..30 {
            match d.pending() {
                DecisionKind::ChooseObject { from, .. } => {
                    chose = true;
                    d.answer(Response::Object(from[0]));
                }
                DecisionKind::Priority if d.game.stack_len() > 0 => d.answer(Response::Pass),
                DecisionKind::Priority => break,
                _ => {
                    let l = legal(&d);
                    d.answer(l[0].clone());
                }
            }
        }
        let v = d.game.view(Audience::Omniscient);
        let aura = v.battlefield.iter().find(|o| d.game.chars(o.id).is_some_and(|c| c.name == "Test Favor"));
        if creature {
            // A single legal object: attached without asking.
            assert!(!chose);
            let aura = aura.expect("it entered");
            assert!(aura.attached.is_some(), "attached as it entered");
            assert_eq!(d.game.life(P0), 23);
        } else {
            assert!(aura.is_none(), "nothing to enchant: it stays in the graveyard");
            assert!(v.players[0].graveyard.iter().any(|o| d.game.chars(o.id).is_some_and(|c| c.name == "Test Favor")));
            assert_eq!(d.game.life(P0), 20, "its enters trigger never fired");
        }
    }
}

/// 303.4f: a spell that isn't an Aura spell but enters as a copy of an Aura (614.1c, 707.2) isn't
/// 303.4f's exception: it is attached to what its controller chooses as it enters. It was checked
/// before the copy was chosen, and every resolving spell was excepted: it entered unattached and
/// died to 704.5m (XMage's EstridsInvocationTest::testCopyAura; Estrid's Invocation, Clever
/// Impersonator).
/// CR: 303.4f, 614.1c, 707.2
#[test]
fn a_spell_entering_as_a_copy_of_an_aura_is_attached() {
    let src = r#"(card "Test Favor" (cost {0}) (types enchantment) (subtypes aura)
  (enchant creature)
  (static (affect (enchanted) (modify-pt 1 1))))
(card "Test Invocation" (cost {0}) (types enchantment)
  (static (replace (enters _ (is this))
    (as-enters (may :by you
      (choose c (permanents (and enchantment (controlled-by you))) :by you)
      (effect :forever (affect this (copy-of c))))))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Runeclaw Bear"], hand: vec!["Test Favor", "Test Invocation"], ..Spec::default() },
        Spec::default(),
    );
    let run = |d: &mut tcg_harness::Driver, name: &str| {
        let o = d.find(P0, name, false);
        d.answer(Response::Cast(o));
        for _ in 0..30 {
            match d.pending() {
                DecisionKind::YesNo { .. } => d.answer(Response::Bool(true)),
                DecisionKind::Priority if d.game.stack_len() > 0 => d.answer(Response::Pass),
                DecisionKind::Priority => break,
                _ => {
                    let l = legal(d);
                    d.answer(l[0].clone());
                }
            }
        }
    };
    run(&mut d, "Test Favor");
    run(&mut d, "Test Invocation");
    let v = d.game.view(Audience::Omniscient);
    let favors: Vec<_> =
        v.battlefield.iter().filter(|o| d.game.chars(o.id).is_some_and(|c| c.name == "Test Favor")).collect();
    assert_eq!(favors.len(), 2, "the copy entered and stayed");
    assert!(favors.iter().all(|o| o.attached.is_some()), "both are attached");
    let bear = d.find(P0, "Runeclaw Bear", true);
    assert_eq!(d.game.chars(bear).map(|c| (c.power, c.toughness)), Some((Some(4), Some(4))));
}

/// 303.4g: an Aura token with nothing it could enchant isn't created; with something, it's
/// attached as it enters (303.4f).
/// CR: 303.4f, 303.4g
#[test]
fn aura_token_with_nothing_to_enchant() {
    let src = r#"(card "Aura Maker" (cost {0}) (types sorcery)
  (spell (create-tokens 1 (token "Aura Tok" (types enchantment) (subtypes aura) (enchant creature)
    (triggered (enters _ (is this)) (gain-life you 3))))))"#;
    for creature in [false, true] {
        let battlefield = if creature { vec!["Runeclaw Bear"] } else { Vec::new() };
        let mut d = tcg_harness::scenario_with(
            cards(src),
            Spec { battlefield, hand: vec!["Aura Maker"], ..Spec::default() },
            Spec::default(),
        );
        cast_as(&mut d, "Aura Maker", tcg_kernel::CastFace::Front, None);
        let v = d.game.view(Audience::Omniscient);
        let tok = v.battlefield.iter().find(|o| d.game.chars(o.id).is_some_and(|c| c.name == "Aura Tok"));
        if creature {
            assert!(tok.expect("created").attached.is_some());
            assert_eq!(d.game.life(P0), 23);
        } else {
            assert!(tok.is_none(), "not created");
            assert_eq!(d.game.life(P0), 20);
        }
    }
}

/// 702.95 Soulbond: entering with another unpaired creature, its controller may pair them; the
/// pair holds while both are creatures under that player's control on the battlefield, and
/// read inside the layers it sees the controller after control-changing effects (found by
/// XMage's SoulbondKeywordTest: a stolen Trusted Forcemage's pair never applied); once broken
/// it stays broken (702.95e).
/// CR: 702.95a, 702.95b, 702.95e
#[test]
fn soulbond() {
    let src = r#"(card "Bounce" (cost {0}) (types instant)
  (spell (target t (permanents creature)) (move t :to hand)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: [["Forest"; 3].as_slice(), &["Runeclaw Bear"]].concat(),
            hand: vec!["Trusted Forcemage", "Bounce"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let o = d.find(P0, "Trusted Forcemage", false);
    d.answer(Response::Cast(o));
    for _ in 0..30 {
        match d.pending() {
            DecisionKind::ManaAbilities | DecisionKind::Pay { .. } => d.pay(vec![]),
            DecisionKind::YesNo { .. } => d.answer(Response::Bool(true)),
            DecisionKind::Priority if d.game.stack_len() > 0 => d.answer(Response::Pass),
            DecisionKind::Priority => break,
            _ => {
                let l = legal(&d);
                d.answer(l[0].clone());
            }
        }
    }
    let pt = |d: &tcg_harness::Driver, n: &str| {
        let o = d.find(P0, n, true);
        d.game.chars(o).map(|c| (c.power, c.toughness)).unwrap()
    };
    assert_eq!(pt(&d, "Trusted Forcemage"), (Some(3), Some(3)), "paired: +1/+1");
    assert_eq!(pt(&d, "Runeclaw Bear"), (Some(3), Some(3)));
    let bear = d.find(P0, "Runeclaw Bear", true);
    cast_as(&mut d, "Bounce", tcg_kernel::CastFace::Front, Some(bear));
    assert_eq!(pt(&d, "Trusted Forcemage"), (Some(2), Some(2)), "unpaired when its partner left");
}

/// 118.3, 101.2: "Players can't pay life or sacrifice creatures to cast spells or activate
/// abilities" (Angel of Jubilation): an ability costing life, or a creature sacrifice, isn't
/// offered; sacrificing a noncreature artifact still is.
/// CR: 118.3, 119.4, 101.2
#[test]
fn cant_pay_life_or_sacrifice_creatures_for_costs() {
    let src = r#"(card "Life Engine" (cost {0}) (types artifact)
  (activated (cost (pay-life 2)) (draw you 1)))
(card "Creature Altar" (cost {0}) (types artifact)
  (activated (cost (sacrifice _ (permanents (and creature (controlled-by you))))) (draw you 1)))
(card "Artifact Altar" (cost {0}) (types artifact)
  (activated (cost (sacrifice _ (permanents (and artifact (not creature) other (controlled-by you))))) (draw you 1)))"#;
    for angel in [false, true] {
        let mut battlefield =
            vec!["Life Engine", "Creature Altar", "Artifact Altar", "Runeclaw Bear", "Memnite", "Ornithopter"];
        if angel {
            battlefield.push("Angel of Jubilation");
        }
        let d = tcg_harness::scenario_with(cards(src), Spec { battlefield, ..Spec::default() }, Spec::default());
        let activatable = |name: &str| {
            let o = d.find(P0, name, true);
            legal(&d).iter().any(|r| matches!(r, Response::Activate { source, .. } if *source == o))
        };
        assert_eq!(activatable("Life Engine"), !angel, "paying life");
        assert_eq!(activatable("Creature Altar"), !angel, "sacrificing a creature");
        assert!(activatable("Artifact Altar"), "sacrificing a noncreature artifact is allowed");
    }
}

/// 118.12: a payment asked as a spell or ability resolves ("unless you pay 3 life", "unless you
/// sacrifice a creature") isn't a cost to cast a spell or activate an ability, so a rule against
/// those (Angel of Jubilation) doesn't stop it (its rulings: "other things may still cause players
/// to pay life or sacrifice creatures, such as a resolving spell or ability"; found by XMage's
/// AngelOfJubilationTest, Athreos's "unless target opponent pays 3 life" never asked), while the
/// activation costs stay forbidden. A life total that can't change forbids paying life for both
/// (119.8).
/// CR: 118.12, 118.3, 119.4, 119.8
#[test]
fn paying_for_an_effect_isnt_a_cost_to_cast_or_activate() {
    let src = r#"(card "Life Engine" (cost {0}) (types artifact)
  (activated (cost (pay-life 2)) (draw you 1)))
(card "Creature Altar" (cost {0}) (types artifact)
  (activated (cost (sacrifice _ (permanents (and creature (controlled-by you))))) (draw you 1)))
(card "Life Toll" (cost {0}) (types sorcery)
  (spell (unless-pays you (cost (pay-life 3)) (draw you 1))))
(card "Creature Toll" (cost {0}) (types sorcery)
  (spell (unless-pays you (cost (sacrifice _ (permanents (and creature (controlled-by you))))) (draw you 1))))
(card "Life Lock" (cost {0}) (types enchantment)
  (static (affect you (life-cant-change))))"#;
    for rule in ["Angel of Jubilation", "Life Lock"] {
        let d = |hand: &str| {
            tcg_harness::scenario_with(
                cards(src),
                Spec {
                    battlefield: vec!["Life Engine", "Creature Altar", "Runeclaw Bear", rule],
                    hand: vec![hand],
                    library: Some(vec!["Forest"; 10]),
                    ..Spec::default()
                },
                Spec::default(),
            )
        };
        // Cast the toll; say yes to paying, pay: whether it was asked, the life, the cards drawn
        // (one when not paid), the Bears left.
        let toll = |name: &str| {
            let mut d = d(name);
            let activatable = |d: &tcg_harness::Driver, name: &str| {
                let o = d.find(P0, name, true);
                legal(d).iter().any(|r| matches!(r, Response::Activate { source, .. } if *source == o))
            };
            assert!(!activatable(&d, "Life Engine"), "{rule}: an ability's life cost stays forbidden");
            assert_eq!(
                activatable(&d, "Creature Altar"),
                rule == "Life Lock",
                "{rule}: an ability's creature sacrifice (forbidden by the Angel only)"
            );
            let bear = d.find(P0, "Runeclaw Bear", true);
            let o = d.find(P0, name, false);
            let hand = |d: &tcg_harness::Driver| d.game.view(Audience::Omniscient).players[0].hand.len();
            let before = hand(&d);
            d.answer(Response::Cast(o));
            let mut asked = false;
            for _ in 0..40 {
                match d.pending() {
                    DecisionKind::YesNo { .. } => {
                        asked = true;
                        d.answer(Response::Bool(true));
                    }
                    DecisionKind::ManaAbilities | DecisionKind::Pay { .. } => d.pay(vec![Response::Object(bear)]),
                    DecisionKind::ChooseObject { .. } => d.answer(Response::Object(bear)),
                    DecisionKind::Priority if d.game.stack_len() > 0 => d.answer(Response::Pass),
                    DecisionKind::Priority => break,
                    k => panic!("unexpected {k:?}"),
                }
            }
            let bears = d
                .game
                .view(Audience::Omniscient)
                .battlefield
                .iter()
                .filter(|o| d.game.chars(o.id).is_some_and(|c| c.name == "Runeclaw Bear"))
                .count();
            // (The toll left the hand.)
            (asked, d.game.life(P0), hand(&d) + 1 - before, bears)
        };
        let angel = rule == "Angel of Jubilation";
        // The Angel: paid (3 life, nothing drawn); a life total that can't change: not asked, drawn.
        let want = if angel { (true, 17, 0, 1) } else { (false, 20, 1, 1) };
        assert_eq!(toll("Life Toll"), want, "{rule}: unless pays life");
        // Sacrificing for the effect: allowed by both (the Bear sacrificed, nothing drawn).
        assert_eq!(toll("Creature Toll"), (true, 20, 0, 0), "{rule}: unless sacrifices a creature");
    }
}

/// 119.8: "a cost that involves having that player pay life can't be paid" by a player who can't
/// lose life, whatever says they can't (here a rule forbidding the loss, as Everybody Lives!
/// does): paying life is losing it (119.4), and a forbidden loss mustn't make the payment free.
/// CR: 119.8, 119.4, 101.2
#[test]
fn a_player_who_cant_lose_life_cant_pay_life() {
    let src = r#"(card "Life Engine" (cost {0}) (types artifact)
  (activated (cost (pay-life 2)) (draw you 1)))
(card "Life Ward" (cost {0}) (types artifact)
  (static (forbid (loses-life you))))"#;
    for ward in [false, true] {
        let mut battlefield = vec!["Life Engine"];
        if ward {
            battlefield.push("Life Ward");
        }
        let d = tcg_harness::scenario_with(cards(src), Spec { battlefield, ..Spec::default() }, Spec::default());
        let o = d.find(P0, "Life Engine", true);
        let offered = legal(&d).iter().any(|r| matches!(r, Response::Activate { source, .. } if *source == o));
        assert_eq!(offered, !ward, "paying life while losing life is forbidden");
    }
}

/// 709.5: a Room cast as one half enters with that half unlocked (709.5d) and only its
/// characteristics; its controller may pay a locked half's mana cost to unlock it (709.5e, a
/// special action at sorcery speed), which triggers "when you unlock this door" (709.5h).
/// CR: 709.5, 709.5d, 709.5e, 709.5h, 116.2m
#[test]
fn rooms() {
    // 201.2a, 709.4a: a fully unlocked Room has two names.
    let src = r#"(card "Name Counter" (cost {0}) (types creature) (pt 0 1)
  (static (affect this (modify-pt (names-among (permanents (subtype room))) 0))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: [["Island"; 6].as_slice(), &["Memnite", "Name Counter"]].concat(),
            hand: vec!["Bottomless Pool // Locker Room"],
            ..Spec::default()
        },
        Spec::default(),
    );
    cast_as(&mut d, "Bottomless Pool // Locker Room", tcg_kernel::CastFace::Half(1), None);
    let room = d
        .game
        .view(Audience::Omniscient)
        .battlefield
        .iter()
        .find(|o| d.game.db().get(o.card.unwrap()).is_some_and(|c| c.name == "Bottomless Pool // Locker Room"))
        .map(|o| o.id)
        .expect("the Room entered");
    let c = d.game.chars(room).unwrap();
    assert_eq!(c.name, "Locker Room", "only the unlocked half's name");
    assert_eq!(c.mana_value, 5);
    let l = legal(&d);
    assert!(l.contains(&Response::UnlockDoor { object: room, half: 0 }), "the locked door can be unlocked: {l:?}");
    assert!(!l.contains(&Response::UnlockDoor { object: room, half: 1 }));
    // Unlocking Bottomless Pool: its trigger returns Memnite.
    let memnite = d.find(P0, "Memnite", true);
    d.answer(Response::UnlockDoor { object: room, half: 0 });
    for _ in 0..30 {
        match d.pending() {
            DecisionKind::ManaAbilities | DecisionKind::Pay { .. } => d.pay(vec![]),
            DecisionKind::ChooseTarget { .. } => d.answer(Response::Target(tcg_kernel::TargetChoice::Object(memnite))),
            DecisionKind::Priority if d.game.stack_len() > 0 => d.answer(Response::Pass),
            DecisionKind::Priority => break,
            _ => {
                let l = legal(&d);
                d.answer(l[0].clone());
            }
        }
    }
    let c = d.game.chars(room).unwrap();
    assert_eq!(c.name, "Bottomless Pool // Locker Room", "both doors unlocked");
    assert_eq!(c.mana_value, 6);
    assert!(
        d.game.view(Audience::Omniscient).players[0]
            .hand
            .iter()
            .any(|o| d.game.chars(o.id).is_some_and(|c| c.name == "Memnite"))
    );
    let counter = d.find(P0, "Name Counter", true);
    assert_eq!(d.game.chars(counter).unwrap().power, Some(2), "two names among the Rooms");
}

/// 603.10a, 702.95: an ability granted to a paired creature ("when this creature dies") looks
/// back in time: it triggers as the creature dies, though leaving ends the pairing (Doom Weaver;
/// a conversion doubt).
/// CR: 603.10a, 702.95e
#[test]
fn granted_dies_trigger_on_a_paired_creature() {
    let src = r#"(card "Kill" (cost {0}) (types instant)
  (spell (target t (permanents creature)) (destroy t)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: [["Swamp"; 6].as_slice(), &["Runeclaw Bear"]].concat(),
            hand: vec!["Doom Weaver", "Kill"],
            library: Some(vec!["Forest"; 20]),
            ..Spec::default()
        },
        Spec::default(),
    );
    let o = d.find(P0, "Doom Weaver", false);
    d.answer(Response::Cast(o));
    for _ in 0..30 {
        match d.pending() {
            DecisionKind::ManaAbilities | DecisionKind::Pay { .. } => d.pay(vec![]),
            DecisionKind::YesNo { .. } => d.answer(Response::Bool(true)),
            DecisionKind::Priority if d.game.stack_len() > 0 => d.answer(Response::Pass),
            DecisionKind::Priority => break,
            _ => {
                let l = legal(&d);
                d.answer(l[0].clone());
            }
        }
    }
    let hand = |d: &tcg_harness::Driver| d.game.view(Audience::Omniscient).players[0].hand.len();
    let before = hand(&d);
    let bear = d.find(P0, "Runeclaw Bear", true);
    cast_as(&mut d, "Kill", tcg_kernel::CastFace::Front, Some(bear));
    // Kill left the hand (-1); the Bear's granted trigger drew 2 (its power).
    assert_eq!(hand(&d), before - 1 + 2, "drew cards equal to the dead creature's power");
}

/// 702.40a Storm: copied once for each other spell cast before it this turn (for-each over a
/// number, cast-before).
/// CR: 702.40a
#[test]
fn storm() {
    let src = r#"(card "Cantrip" (cost {0}) (types instant) (spell (gain-life you 0)))
(card "Cantrip Two" (cost {0}) (types instant) (spell (gain-life you 0)))
(card "Storm Gain" (cost {0}) (types instant) (spell (gain-life you 1)) (keyword storm))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { hand: vec!["Cantrip", "Cantrip Two", "Storm Gain"], ..Spec::default() },
        Spec::default(),
    );
    cast_as(&mut d, "Cantrip", tcg_kernel::CastFace::Front, None);
    cast_as(&mut d, "Cantrip Two", tcg_kernel::CastFace::Front, None);
    cast_as(&mut d, "Storm Gain", tcg_kernel::CastFace::Front, None);
    assert_eq!(d.game.life(P0), 23, "the spell and two copies");
}

/// 120.2b: `:noncombat` damage patterns; 701.39a bolster: the creature with the least toughness.
/// CR: 120.2b, 701.39a
#[test]
fn noncombat_damage_and_bolster() {
    let src = r#"(card "Burn Watch" (cost {0}) (types enchantment)
  (triggered (dealt-damage :to-player (_ (opponents)) :noncombat) (gain-life you 1)))
(card "Shock Them" (cost {0}) (types instant) (spell (for-each p (opponents) (damage this 2 p))))
(card "Bolster Two" (cost {0}) (types sorcery) (spell (bolster 2)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Burn Watch", "Runeclaw Bear", "Memnite"],
            hand: vec!["Shock Them", "Bolster Two"],
            ..Spec::default()
        },
        Spec::default(),
    );
    cast_as(&mut d, "Shock Them", tcg_kernel::CastFace::Front, None);
    assert_eq!(d.game.life(P1), 18);
    assert_eq!(d.game.life(P0), 21, "noncombat damage to an opponent");
    cast_as(&mut d, "Bolster Two", tcg_kernel::CastFace::Front, None);
    let m = d.find(P0, "Memnite", true);
    assert_eq!(d.game.chars(m).unwrap().power, Some(3), "Memnite (toughness 1) got the counters");
}

/// 120.10: excess damage is the damage beyond lethal (toughness less damage already marked; any
/// from a deathtouch source), computed as the damage is dealt.
/// CR: 120.10, 120.6, 702.2c
#[test]
fn excess_damage() {
    let src = r#"(card "Excess Bolt" (cost {0}) (types instant)
  (spell (target t creature-permanent) (damage this 6 t) (gain-life you (excess-damage t))))
(card "Deadly Bolt" (cost {0}) (types instant) (keyword deathtouch)
  (spell (target t creature-permanent) (damage this 3 t) (gain-life you (excess-damage t))))
(card "Nick" (cost {0}) (types instant)
  (spell (target t creature-permanent) (damage this 1 t)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Runeclaw Bear", "Alpha Tyrranax"],
            hand: vec!["Excess Bolt", "Deadly Bolt", "Nick"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let bear = d.find(P0, "Runeclaw Bear", true);
    cast_as(&mut d, "Excess Bolt", tcg_kernel::CastFace::Front, Some(bear));
    assert_eq!(d.game.life(P0), 24, "6 to a 2/2: 4 excess");
    // Alpha Tyrranax is 6/5: 1 marked, then 3 from a deathtouch source: lethal is 1, excess 2.
    let rex = d.find(P0, "Alpha Tyrranax", true);
    cast_as(&mut d, "Nick", tcg_kernel::CastFace::Front, Some(rex));
    cast_as(&mut d, "Deadly Bolt", tcg_kernel::CastFace::Front, Some(rex));
    assert_eq!(d.game.life(P0), 26, "deathtouch: lethal is 1");
}

/// 701.22b, 701.22d: "whenever you scry" triggers after a scry, never for scry 0.
/// CR: 701.22b, 701.22d
#[test]
fn scry_triggers() {
    let src = r#"(card "Scry Watch" (cost {0}) (types enchantment)
  (triggered (acts you :action scry) (gain-life you 1)))
(card "Scry Two" (cost {0}) (types sorcery) (spell (scry you 2)))
(card "Scry Zero" (cost {0}) (types sorcery) (spell (scry you 0)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Scry Watch"],
            hand: vec!["Scry Two", "Scry Zero"],
            library: Some(vec!["Forest"; 10]),
            ..Spec::default()
        },
        Spec::default(),
    );
    cast_as(&mut d, "Scry Zero", tcg_kernel::CastFace::Front, None);
    assert_eq!(d.game.life(P0), 20, "scry 0 is no scry");
    let o = d.find(P0, "Scry Two", false);
    d.answer(Response::Cast(o));
    for _ in 0..30 {
        match d.pending() {
            DecisionKind::Priority if d.game.stack_len() > 0 => d.answer(Response::Pass),
            DecisionKind::Priority => break,
            _ => {
                let l = legal(&d);
                d.answer(l[0].clone());
            }
        }
    }
    assert_eq!(d.game.life(P0), 21);
}

/// 707.10, 111.12: a copy of a permanent spell (storm) resolves into a token.
/// CR: 707.10, 702.40a
#[test]
fn copy_of_a_permanent_spell_becomes_a_token() {
    let src = r#"(card "Cantrip" (cost {0}) (types instant) (spell (gain-life you 0)))
(card "Storm Bear" (cost {0}) (types creature) (subtypes bear) (pt 2 2) (keyword storm))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { hand: vec!["Cantrip", "Storm Bear"], ..Spec::default() },
        Spec::default(),
    );
    cast_as(&mut d, "Cantrip", tcg_kernel::CastFace::Front, None);
    cast_as(&mut d, "Storm Bear", tcg_kernel::CastFace::Front, None);
    let v = d.game.view(Audience::Omniscient);
    let bears: Vec<bool> = v
        .battlefield
        .iter()
        .filter(|o| d.game.chars(o.id).is_some_and(|c| c.name == "Storm Bear"))
        .map(|o| o.token)
        .collect();
    assert_eq!(bears.len(), 2);
    assert_eq!(bears.iter().filter(|t| **t).count(), 1, "the copy is a token");
}

/// "When this is put into a graveyard from anywhere" written as two triggers (from the
/// battlefield, looking back; from any other zone, `:zone graveyard`): exactly one triggers per
/// move (Kozilek, Emrakul, Ulamog; a conversion doubt).
/// CR: 603.10a, 603.6d
#[test]
fn put_into_a_graveyard_from_anywhere() {
    let src = r#"(card "Gy Watcher" (cost {0}) (types creature) (pt 1 1)
  (triggered (moves _ (is this) :to graveyard) :zone graveyard (gain-life you 1)))
(card "Kill" (cost {0}) (types instant) (spell (target t (permanents creature)) (destroy t)))
(card "Toss" (cost {0}) (types sorcery) (spell (discard (cards-in you hand (name "Gy Watcher")))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Gy Watcher"], hand: vec!["Kill", "Toss", "Gy Watcher"], ..Spec::default() },
        Spec::default(),
    );
    let w = d.find(P0, "Gy Watcher", true);
    cast_as(&mut d, "Kill", tcg_kernel::CastFace::Front, Some(w));
    assert_eq!(d.game.life(P0), 21, "dies: one trigger");
    cast_as(&mut d, "Toss", tcg_kernel::CastFace::Front, None);
    assert_eq!(d.game.life(P0), 22, "discarded: one trigger");
}

/// 113.7a, 702.40a: storm's copies are made even if the spell was countered before its trigger
/// resolves: it's copied as it last existed on the stack (found by XMage's StormTest).
/// CR: 702.40a, 113.7a, 707.10
#[test]
fn storm_copies_a_countered_spell() {
    let src = r#"(card "Cantrip" (cost {0}) (types instant) (spell (gain-life you 0)))
(card "Storm Gain" (cost {0}) (types instant) (spell (gain-life you 1)) (keyword storm))
(card "Cancel It" (cost {0}) (types instant) (spell (target s (spells any)) (counter s)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { hand: vec!["Cantrip", "Storm Gain", "Cancel It"], ..Spec::default() },
        Spec::default(),
    );
    cast_as(&mut d, "Cantrip", tcg_kernel::CastFace::Front, None);
    let o = d.find(P0, "Storm Gain", false);
    d.answer(Response::Cast(o));
    // The storm trigger is on the stack above the spell: counter the spell first.
    let spell = d.game.view(Audience::Omniscient).stack.first().unwrap().id;
    let c = d.find(P0, "Cancel It", false);
    d.answer(Response::Cast(c));
    for _ in 0..30 {
        match d.pending() {
            DecisionKind::ChooseTarget { .. } => d.answer(Response::Target(tcg_kernel::TargetChoice::Object(spell))),
            DecisionKind::Priority if d.game.stack_len() > 0 => d.answer(Response::Pass),
            DecisionKind::Priority => break,
            _ => {
                let l = legal(&d);
                d.answer(l[0].clone());
            }
        }
    }
    assert_eq!(d.game.life(P0), 21, "the original was countered; its one copy resolved");
}

/// 107.4c: {C} in a cost is paid only with colorless mana (Eldrazi: Flayer of Loyalties).
/// CR: 107.4c, 202.3
#[test]
fn colorless_mana_symbol() {
    let src = r#"(card "C Spell" (cost {2}{C}) (types sorcery) (spell (gain-life you 3)))"#;
    for wastes in [false, true] {
        let lands = if wastes { vec!["Wastes", "Mountain", "Mountain"] } else { vec!["Mountain"; 3] };
        let mut d = tcg_harness::scenario_with(
            cards(src),
            Spec { battlefield: lands, hand: vec!["C Spell"], ..Spec::default() },
            Spec::default(),
        );
        let o = d.find(P0, "C Spell", false);
        assert_eq!(d.game.chars(o).unwrap().mana_value, 3);
        let castable = legal(&d).contains(&Response::Cast(o));
        assert_eq!(castable, wastes, "only colorless mana pays {{C}}");
        if wastes {
            cast_as(&mut d, "C Spell", tcg_kernel::CastFace::Front, None);
            assert_eq!(d.game.life(P0), 23);
        }
    }
}

/// 608.2g, 400.7: `(as s (play-free X))` binds the spell the cast put on the stack, so an effect
/// can follow it ("if that spell would be put into a graveyard, exile it instead": Toshiro
/// Umezawa, Storm of Memories; agents found the binding empty).
/// CR: 608.2g, 400.7
#[test]
fn spell_cast_during_resolution_can_be_followed() {
    let src = r#"(card "Gain Two" (cost {0}) (types instant) (spell (gain-life you 2)))
(card "Recaster" (cost {0}) (types sorcery)
  (spell
    (choose c (cards-in you graveyard instant) :by you)
    (as s (play-free c))
    (effect :forever (replace (moves h (is s) :to graveyard) (instead (exile h))))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { hand: vec!["Recaster"], graveyard: vec!["Gain Two"], ..Spec::default() },
        Spec::default(),
    );
    cast_as(&mut d, "Recaster", tcg_kernel::CastFace::Front, None);
    for _ in 0..20 {
        match d.pending() {
            DecisionKind::Priority if d.game.stack_len() > 0 => d.answer(Response::Pass),
            DecisionKind::Priority => break,
            _ => {
                let l = legal(&d);
                d.answer(l[0].clone());
            }
        }
    }
    assert_eq!(d.game.life(P0), 22, "the free cast resolved");
    let v = d.game.view(Audience::Omniscient);
    assert!(v.exile.iter().any(|o| d.game.chars(o.id).is_some_and(|c| c.name == "Gain Two")), "exiled instead");
    assert!(!v.players[0].graveyard.iter().any(|o| d.game.chars(o.id).is_some_and(|c| c.name == "Gain Two")));
}

/// 700.2: "Choose two —": exactly two different modes (Kozilek's Command, the Commands, the
/// charms): the choice is a set of exactly that many.
/// CR: 700.2, 700.2d
#[test]
fn choose_two_modes() {
    let src = r#"(card "Pick Two" (cost {0}) (types sorcery)
  (spell (choose-one :count 2
    (mode (gain-life you 1))
    (mode (gain-life you 2))
    (mode (gain-life you 4)))))"#;
    let mut d =
        tcg_harness::scenario_with(cards(src), Spec { hand: vec!["Pick Two"], ..Spec::default() }, Spec::default());
    let o = d.find(P0, "Pick Two", false);
    d.answer(Response::Cast(o));
    let DecisionKind::ChooseNumber { reason: tcg_kernel::Reason::Mode, .. } = d.pending() else {
        panic!("modes first")
    };
    let numbers: Vec<u32> =
        legal(&d).iter().filter_map(|r| if let Response::Number(n) = r { Some(*n) } else { None }).collect();
    assert_eq!(numbers, vec![3, 5, 6], "exactly two modes");
    d.answer(Response::Number(5));
    for _ in 0..20 {
        match d.pending() {
            DecisionKind::Priority if d.game.stack_len() > 0 => d.answer(Response::Pass),
            DecisionKind::Priority => break,
            _ => {
                let l = legal(&d);
                d.answer(l[0].clone());
            }
        }
    }
    assert_eq!(d.game.life(P0), 25, "modes 1 and 3");
}

/// 702.42 Entwine: the mode question offers each mode (a set of one), or all of them; all of
/// them is the entwine cost chosen, paid with the spell (here 2 life), each mode then running in
/// the order written, and `(cast-via entwine)` true; one mode costs nothing more. With three modes
/// and "choose two", the sets of two or all three.
/// CR: 702.42a, 702.42b, 601.2b, 601.2f
#[test]
fn entwine() {
    let src = r#"(card "Twin Gift" (cost {0}) (types sorcery)
  (keyword entwine (cost (pay-life 2)))
  (spell (choose-one :entwine
    (mode (gain-life you 5))
    (mode (put-counters you energy 1) (if (holds this (cast-via entwine)) (put-counters you energy 10))))))"#;
    for (answer, life, energy) in [(1, 25, 0), (2, 20, 1), (3, 23, 11)] {
        let mut d = tcg_harness::scenario_with(
            cards(src),
            Spec { hand: vec!["Twin Gift"], ..Spec::default() },
            Spec::default(),
        );
        let o = d.find(P0, "Twin Gift", false);
        d.answer(Response::Cast(o));
        let DecisionKind::ChooseNumber { reason: tcg_kernel::Reason::Mode, .. } = d.pending() else {
            panic!("modes first")
        };
        let numbers: Vec<u32> =
            legal(&d).iter().filter_map(|r| if let Response::Number(n) = r { Some(*n) } else { None }).collect();
        assert_eq!(numbers, vec![1, 2, 3], "each mode, or all");
        d.answer(Response::Number(answer));
        for _ in 0..20 {
            match d.pending() {
                DecisionKind::Priority if d.game.stack_len() > 0 => d.answer(Response::Pass),
                DecisionKind::Priority => break,
                DecisionKind::ChooseNumber { reason: tcg_kernel::Reason::OptionalCost(_), .. } => {
                    panic!("the entwine cost isn't asked again")
                }
                _ => {
                    let l = legal(&d);
                    d.answer(l[0].clone());
                }
            }
        }
        let energy_now = d.game.view(Audience::Omniscient).players[0]
            .counters
            .iter()
            .find(|(k, _)| k == "energy")
            .map_or(0, |c| c.1);
        assert_eq!((d.game.life(P0), energy_now), (life, energy), "answer {answer}");
    }
    let src = r#"(card "Three Gifts" (cost {0}) (types sorcery)
  (keyword entwine (cost (pay-life 2)))
  (spell (choose-one :count 2 :entwine
    (mode (gain-life you 1))
    (mode (gain-life you 2))
    (mode (gain-life you 4)))))"#;
    for (answer, life) in [(6, 26), (7, 25)] {
        let mut d = tcg_harness::scenario_with(
            cards(src),
            Spec { hand: vec!["Three Gifts"], ..Spec::default() },
            Spec::default(),
        );
        let o = d.find(P0, "Three Gifts", false);
        d.answer(Response::Cast(o));
        let numbers: Vec<u32> =
            legal(&d).iter().filter_map(|r| if let Response::Number(n) = r { Some(*n) } else { None }).collect();
        assert_eq!(numbers, vec![3, 5, 6, 7], "two modes, or all three");
        d.answer(Response::Number(answer));
        for _ in 0..20 {
            match d.pending() {
                DecisionKind::Priority if d.game.stack_len() > 0 => d.answer(Response::Pass),
                DecisionKind::Priority => break,
                _ => {
                    let l = legal(&d);
                    d.answer(l[0].clone());
                }
            }
        }
        assert_eq!(d.game.life(P0), life, "answer {answer}");
    }
}

/// 702.74a Evoke, built on a named alternative cost (118.9, `:as evoke`) and `(cast-via evoke)`:
/// cast for its evoke cost, it enters, its enters trigger happens, and it's sacrificed; cast
/// normally, it stays.
/// CR: 702.74a, 118.9
#[test]
fn evoke() {
    let src = r#"(card "Evoker" (cost {3}) (types creature) (pt 2 2)
  (keyword evoke {0})
  (triggered (enters _ (is this)) (gain-life you 2)))"#;
    for evoked in [true, false] {
        let mut d = tcg_harness::scenario_with(
            cards(src),
            Spec { battlefield: vec!["Plains"; 3], hand: vec!["Evoker"], ..Spec::default() },
            Spec::default(),
        );
        let o = d.find(P0, "Evoker", false);
        d.answer(Response::Cast(o));
        for _ in 0..30 {
            match d.pending() {
                DecisionKind::ChooseNumber { reason: tcg_kernel::Reason::CastingCost, .. } => {
                    let Some(tcg_kernel::DecisionContext::Cast { ways, .. }) = d.game.decision_context() else {
                        panic!()
                    };
                    let i = ways.iter().position(|w| w.0.is_some() == evoked).unwrap();
                    d.answer(Response::Number(i as u32));
                }
                DecisionKind::ManaAbilities | DecisionKind::Pay { .. } => d.pay(vec![]),
                DecisionKind::Priority if d.game.stack_len() > 0 => d.answer(Response::Pass),
                DecisionKind::Priority => break,
                _ => {
                    let l = legal(&d);
                    d.answer(l[0].clone());
                }
            }
        }
        assert_eq!(d.game.life(P0), 22, "its enters trigger happened");
        let on = d
            .game
            .view(Audience::Omniscient)
            .battlefield
            .iter()
            .any(|x| d.game.chars(x.id).is_some_and(|c| c.name == "Evoker"));
        assert_eq!(on, !evoked, "evoked: sacrificed");
    }
}

/// A granted triggered keyword isn't redundant with another instance: each triggers (702.85c,
/// 702.108b prowess; Zhulodok's "cascade, cascade"). Static keywords like flying stay redundant.
/// CR: 702.108b, 702.85c, 702.9c
#[test]
fn granted_triggered_keywords_stack() {
    let src = r#"(card "Double Prowess" (cost {0}) (types enchantment)
  (static (affect (permanents (and creature (controlled-by you)))
    (add-ability (keyword prowess)) (add-ability (keyword prowess))
    (add-ability (keyword flying)) (add-ability (keyword flying)))))
(card "Cantrip" (cost {0}) (types instant) (spell (gain-life you 0)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Double Prowess", "Memnite"], hand: vec!["Cantrip"], ..Spec::default() },
        Spec::default(),
    );
    let m = d.find(P0, "Memnite", true);
    assert!(d.game.chars(m).unwrap().has("flying"));
    cast_as(&mut d, "Cantrip", tcg_kernel::CastFace::Front, None);
    assert_eq!(d.game.chars(m).unwrap().power, Some(3), "two prowess triggers: +2/+2");
}

/// 119.7: a player who can't gain life doesn't (Atarka's Command).
/// CR: 119.7
#[test]
fn cant_gain_life() {
    let src = r#"(card "No Gain" (cost {0}) (types enchantment) (static (affect you (cant-gain-life))))
(card "Gain Three" (cost {0}) (types sorcery) (spell (gain-life you 3)))"#;
    for blocked in [false, true] {
        let battlefield = if blocked { vec!["No Gain"] } else { Vec::new() };
        let mut d = tcg_harness::scenario_with(
            cards(src),
            Spec { battlefield, hand: vec!["Gain Three"], ..Spec::default() },
            Spec::default(),
        );
        cast_as(&mut d, "Gain Three", tcg_kernel::CastFace::Front, None);
        assert_eq!(d.game.life(P0), if blocked { 20 } else { 23 });
    }
}

/// 702.79a Persist (and 702.93a undying, its mirror): it returns with a -1/-1 counter the first
/// time; with one on it, it stays in the graveyard (`(move … :with-counters …)`, 122.6).
/// CR: 702.79a, 702.93a, 122.6
#[test]
fn persist() {
    let src = r#"(card "Persister" (cost {0}) (types creature) (pt 2 2) (keyword persist))
(card "Kill" (cost {0}) (types instant) (spell (target t (permanents creature)) (destroy t)))
(card "Kill Again" (cost {0}) (types instant) (spell (target t (permanents creature)) (destroy t)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Persister"], hand: vec!["Kill", "Kill Again"], ..Spec::default() },
        Spec::default(),
    );
    let p = d.find(P0, "Persister", true);
    cast_as(&mut d, "Kill", tcg_kernel::CastFace::Front, Some(p));
    let back = d.find(P0, "Persister", true);
    let c = d.game.chars(back).unwrap();
    assert_eq!((c.power, c.toughness), (Some(1), Some(1)), "returned with a -1/-1 counter");
    cast_as(&mut d, "Kill Again", tcg_kernel::CastFace::Front, Some(back));
    let on = d
        .game
        .view(Audience::Omniscient)
        .battlefield
        .iter()
        .any(|x| d.game.chars(x.id).is_some_and(|c| c.name == "Persister"));
    assert!(!on, "it had a -1/-1 counter: it stays dead");
}

/// 601.2h: "if {R}{R} was spent to cast it" reads the mana spent on the spell, kept on the
/// permanent it became (the hybrid evoke Elementals: Catharsis, Deceit, Vibrance…).
/// CR: 601.2h
#[test]
fn mana_spent_to_cast() {
    let src = r#"(card "Hybrid Thing" (cost {R/W}{R/W}) (types creature) (pt 1 1)
  (triggered (enters _ (is this)) :if (>= (mana-spent this red) 2) (gain-life you 5)))"#;
    for (lands, expected) in [(vec!["Mountain", "Mountain"], 25), (vec!["Mountain", "Plains"], 20)] {
        let mut d = tcg_harness::scenario_with(
            cards(src),
            Spec { battlefield: lands, hand: vec!["Hybrid Thing"], ..Spec::default() },
            Spec::default(),
        );
        cast_as(&mut d, "Hybrid Thing", tcg_kernel::CastFace::Front, None);
        assert_eq!(d.game.life(P0), expected);
    }
}

/// 608.2h: `(was X PRED)` reads a sacrificed creature as it last existed (`holds` needs it to
/// still exist: "if the sacrificed creature was legendary", Gríma Wormtongue; a conversion
/// doubt).
/// CR: 608.2h
#[test]
fn was_reads_last_known_information() {
    let src = r#"(card "Altar of Legends" (cost {0}) (types artifact)
  (activated (cost (sacrifice s (permanents (and creature (controlled-by you)))))
    (if (was s (supertype legendary)) (gain-life you 3))))
(card "Legend Bear" (cost {0}) (supertypes legendary) (types creature) (pt 2 2))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Altar of Legends", "Legend Bear"], ..Spec::default() },
        Spec::default(),
    );
    let altar = d.find(P0, "Altar of Legends", true);
    let r = legal(&d).into_iter().find(|r| matches!(r, Response::Activate { source, .. } if *source == altar)).unwrap();
    d.answer(r);
    for _ in 0..20 {
        match d.pending() {
            DecisionKind::Priority if d.game.stack_len() > 0 => d.answer(Response::Pass),
            DecisionKind::Priority => break,
            _ => {
                let l = legal(&d);
                d.answer(l[0].clone());
            }
        }
    }
    assert_eq!(d.game.life(P0), 23);
}

/// "Whenever an opponent draws their second card each turn": `:nth` counts each player's own
/// events (Kraum, Defacing Duskmage; conversion agents found it counted all opponents together).
/// CR: 603.2
#[test]
fn nth_counts_per_player() {
    let src = r#"(card "Second Draw Watch" (cost {0}) (types enchantment)
  (triggered (draws (opponents)) :nth 2 (gain-life you 1)))
(card "Each Draws" (cost {0}) (types sorcery) (spell (for-each p (opponents) (draw p 1))))
(card "Each Draws Again" (cost {0}) (types sorcery) (spell (for-each p (opponents) (draw p 1))))"#;
    let lib = Some(vec!["Forest"; 10]);
    let mut d = tcg_harness::scenario_with_n(
        cards(src),
        vec![
            Spec {
                battlefield: vec!["Second Draw Watch"],
                hand: vec!["Each Draws", "Each Draws Again"],
                library: lib.clone(),
                ..Spec::default()
            },
            Spec { library: lib.clone(), ..Spec::default() },
            Spec { library: lib, ..Spec::default() },
        ],
        tcg_kernel::Options { scenario: true, ..tcg_kernel::Options::default() },
    );
    cast_as(&mut d, "Each Draws", tcg_kernel::CastFace::Front, None);
    assert_eq!(d.game.life(P0), 20, "each opponent's first card: no trigger");
    cast_as(&mut d, "Each Draws Again", tcg_kernel::CastFace::Front, None);
    assert_eq!(d.game.life(P0), 22, "each opponent's second card: one trigger each");
}

/// 615.12: "Damage can't be prevented" makes prevention effects prevent nothing (Skullcrack,
/// Leyline of Punishment, Sunspine Lynx), though their additional effects still happen.
/// CR: 615.12, 615.12a
#[test]
fn damage_cant_be_prevented() {
    let src = r#"(card "Shield" (cost {0}) (types enchantment) (static (prevent (dealt-damage :to-player (_ you)))))
(card "No Prevention" (cost {0}) (types enchantment) (static (affect (players) (damage-cant-be-prevented))))
(card "Self Shock" (cost {0}) (types instant) (spell (damage this 2 you)))"#;
    for rule in [false, true] {
        let mut battlefield = vec!["Shield"];
        if rule {
            battlefield.push("No Prevention");
        }
        let mut d = tcg_harness::scenario_with(
            cards(src),
            Spec { battlefield, hand: vec!["Self Shock"], ..Spec::default() },
            Spec::default(),
        );
        cast_as(&mut d, "Self Shock", tcg_kernel::CastFace::Front, None);
        assert_eq!(d.game.life(P0), if rule { 18 } else { 20 });
    }
    // 615.12: the prevention effect still applies, preventing nothing, and its additional effect
    // happens: "that much" is the damage, "prevented this way" none (Polukranos, Phyrexian Hydra).
    let src = r#"(card "Echo Shield" (cost {0}) (types enchantment)
  (static (prevent (dealt-damage :to-player (_ you) :amount n) :then (gain-life you (+ n prevented)))))
(card "No Prevention" (cost {0}) (types enchantment) (static (affect (players) (damage-cant-be-prevented))))
(card "Self Shock" (cost {0}) (types instant) (spell (damage this 2 you)))"#;
    for rule in [false, true] {
        let mut battlefield = vec!["Echo Shield"];
        if rule {
            battlefield.push("No Prevention");
        }
        let mut d = tcg_harness::scenario_with(
            cards(src),
            Spec { battlefield, hand: vec!["Self Shock"], ..Spec::default() },
            Spec::default(),
        );
        cast_as(&mut d, "Self Shock", tcg_kernel::CastFace::Front, None);
        assert_eq!(d.game.life(P0), if rule { 20 - 2 + 2 } else { 20 + 2 + 2 });
    }
}

/// 122.6: counters a permanent enters with are judged on the permanent it will be: "creatures
/// you control can't have -1/-1 counters placed on them" (Melira) stops persist's counter (found
/// by XMage's PersistTest).
/// CR: 122.6, 122.1
#[test]
fn entering_counters_respect_cant_have_counters() {
    let src = r#"(card "Persister" (cost {0}) (types creature) (pt 2 2) (keyword persist))
(card "No Minus" (cost {0}) (types enchantment)
  (static (affect (permanents (and creature (controlled-by you))) (cant-have-counters -1/-1))))
(card "Kill" (cost {0}) (types instant) (spell (target t (permanents creature)) (destroy t)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Persister", "No Minus"], hand: vec!["Kill"], ..Spec::default() },
        Spec::default(),
    );
    let p = d.find(P0, "Persister", true);
    cast_as(&mut d, "Kill", tcg_kernel::CastFace::Front, Some(p));
    let back = d.find(P0, "Persister", true);
    let c = d.game.chars(back).unwrap();
    assert_eq!((c.power, c.toughness), (Some(2), Some(2)), "no -1/-1 counter");
}

/// 702.171 Saddle: tapping other creatures with total power N saddles it until end of turn (a
/// designation, `saddled`).
/// CR: 702.171a, 702.171b, 702.171c
#[test]
fn saddle() {
    let src = r#"(card "Mount" (cost {0}) (types creature) (pt 3 3) (keyword saddle 2)
  (static (affect (permanents (and (is this) saddled)) (modify-pt 2 0)))
  (static (affect (permanents (is (saddlers this))) (modify-pt 0 5))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Mount", "Runeclaw Bear"], ..Spec::default() },
        Spec::default(),
    );
    let m = d.find(P0, "Mount", true);
    assert_eq!(d.game.chars(m).unwrap().power, Some(3));
    let r = legal(&d)
        .into_iter()
        .find(|r| matches!(r, Response::Activate { source, .. } if *source == m))
        .expect("saddle offered");
    d.answer(r);
    for _ in 0..20 {
        match d.pending() {
            DecisionKind::Priority if d.game.stack_len() > 0 => d.answer(Response::Pass),
            DecisionKind::Priority => break,
            _ => {
                let l = legal(&d);
                d.answer(l[0].clone());
            }
        }
    }
    assert_eq!(d.game.chars(m).unwrap().power, Some(5), "saddled");
    // 702.171c: the creature tapped for the cost saddled it, for the rest of the turn.
    let bear = d.find(P0, "Runeclaw Bear", true);
    assert_eq!(d.game.chars(bear).unwrap().toughness, Some(7), "the bear saddled it");
    d.pass_until(|g| g.turn_number() == 2);
    assert_eq!(d.game.chars(m).unwrap().power, Some(3), "until end of turn");
    assert_eq!(d.game.chars(bear).unwrap().toughness, Some(2), "this turn only");
}

/// 702.138a Escape: cast from the graveyard for its escape cost (mana and other cards exiled), a
/// named cost (`(cast-via escape)`: "escapes with a +1/+1 counter").
/// CR: 702.138a, 702.138c
#[test]
fn escape() {
    let src = r#"(card "Escaper" (cost {3}) (types creature) (pt 1 1)
  (keyword escape (cost {0} (exile-from _ (cards-in you graveyard (not (is this))) :count 1)))
  (static (replace (enters _ (is this)) :if (holds this (cast-via escape)) (modify (with-counters +1/+1 1)))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { graveyard: vec!["Escaper", "Forest"], ..Spec::default() },
        Spec::default(),
    );
    let gy = d.game.view(Audience::Omniscient).players[0].graveyard.clone();
    let esc = gy.iter().find(|o| d.game.chars(o.id).is_some_and(|c| c.name == "Escaper")).unwrap().id;
    assert!(legal(&d).contains(&Response::Cast(esc)), "castable from the graveyard");
    let forest = gy.iter().find(|o| d.game.chars(o.id).is_some_and(|c| c.name == "Forest")).unwrap().id;
    d.answer(Response::Cast(esc));
    for _ in 0..30 {
        match d.pending() {
            DecisionKind::ManaAbilities | DecisionKind::Pay { .. } => d.pay(vec![Response::Object(forest)]),
            DecisionKind::Priority if d.game.stack_len() > 0 => d.answer(Response::Pass),
            DecisionKind::Priority => break,
            _ => {
                let l = legal(&d);
                d.answer(l[0].clone());
            }
        }
    }
    let e = d.find(P0, "Escaper", true);
    assert_eq!(d.game.chars(e).unwrap().power, Some(2), "escaped with a +1/+1 counter");
    assert!(
        d.game.view(Audience::Omniscient).exile.iter().any(|o| d.game.chars(o.id).is_some_and(|c| c.name == "Forest"))
    );
}

/// 608.2h: the mana spent on a spell that has left the stack (countered before a cast trigger
/// resolves) is read as it last existed (Roiling Vortex, Expressive Firedancer; a conversion
/// agent found it read 0).
/// CR: 608.2h, 601.2h
#[test]
fn mana_spent_on_a_countered_spell() {
    let src = r#"(card "Spent Watch" (cost {0}) (types enchantment)
  (triggered (casts s (and instant (not (name "Cancel It"))) :by you) (gain-life you (mana-spent s))))
(card "Red Ping" (cost {R}) (types instant) (spell (gain-life you 0)))
(card "Cancel It" (cost {0}) (types instant) (spell (target s (spells any)) (counter s)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Spent Watch", "Mountain"], hand: vec!["Red Ping", "Cancel It"], ..Spec::default() },
        Spec::default(),
    );
    let o = d.find(P0, "Red Ping", false);
    d.answer(Response::Cast(o));
    for _ in 0..10 {
        match d.pending() {
            DecisionKind::ManaAbilities | DecisionKind::Pay { .. } => d.pay(vec![]),
            _ => break,
        }
    }
    let spell = d.game.view(Audience::Omniscient).stack.first().unwrap().id;
    let c = d.find(P0, "Cancel It", false);
    d.answer(Response::Cast(c));
    for _ in 0..30 {
        match d.pending() {
            DecisionKind::ChooseTarget { .. } => d.answer(Response::Target(tcg_kernel::TargetChoice::Object(spell))),
            DecisionKind::Priority if d.game.stack_len() > 0 => d.answer(Response::Pass),
            DecisionKind::Priority => break,
            _ => {
                let l = legal(&d);
                d.answer(l[0].clone());
            }
        }
    }
    assert_eq!(d.game.life(P0), 21, "1 mana was spent on the countered spell");
}

/// 106.3, 601.2h: "if mana from a Treasure was spent to cast it": the mana's source as it was
/// when it produced the mana (a Treasure sacrificed for its own mana), counted per unit. (Writing
/// it found that a mana ability whose cost sacrificed its source added no mana: 113.7a.)
/// CR: 106.3, 601.2h, 113.7a
#[test]
fn mana_spent_from_a_treasure() {
    let src = r#"(card "Hoard Watch" (cost {0}) (types enchantment)
  (triggered (casts s any :by you) (gain-life you (mana-spent s :from (subtype treasure)))))
(card "Old Treasure" (cost {0}) (types artifact) (subtypes treasure)
  (activated (cost (tap) (sacrifice _ (permanents (is this)))) (add-mana you (one-of W U B R G))))
(card "Two Ping" (cost {1}{R}) (types instant) (spell (gain-life you 0)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Hoard Watch", "Old Treasure", "Mountain"],
            hand: vec!["Two Ping"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let o = d.find(P0, "Two Ping", false);
    let t = d.find(P0, "Old Treasure", true);
    d.answer(Response::Cast(o));
    for _ in 0..30 {
        match d.pending() {
            DecisionKind::ChooseObject { .. } => d.answer(Response::Object(t)),
            DecisionKind::Priority if d.game.stack_len() > 0 => d.answer(Response::Pass),
            DecisionKind::Priority => break,
            _ => {
                let l = legal(&d);
                d.answer(l[0].clone());
            }
        }
    }
    assert_eq!(d.game.life(P0), 21, "one of the two mana came from a Treasure");
}

/// 702.27a Buyback: an optional additional cost asked as the spell is cast (601.2b, 601.2f);
/// paid, the spell returns to its owner's hand as it resolves instead of the graveyard.
/// CR: 702.27a, 601.2b, 601.2f
#[test]
fn buyback() {
    let src = r#"(card "Buy Ping" (cost {R}) (types instant)
  (spell (target t (players)) (damage this 1 t))
  (keyword buyback (cost {3})))"#;
    for pay in [false, true] {
        let mut d = tcg_harness::scenario_with(
            cards(src),
            Spec {
                battlefield: vec!["Mountain", "Mountain", "Mountain", "Mountain"],
                hand: vec!["Buy Ping"],
                ..Spec::default()
            },
            Spec::default(),
        );
        let o = d.find(P0, "Buy Ping", false);
        d.answer(Response::Cast(o));
        let mut asked = false;
        for _ in 0..40 {
            match d.pending() {
                DecisionKind::ChooseNumber { reason: tcg_kernel::Reason::OptionalCost(l), .. } => {
                    assert_eq!(l, "buyback");
                    asked = true;
                    d.answer(Response::Number(u32::from(pay)));
                }
                DecisionKind::ChooseTarget { .. } => d.answer(Response::Target(tcg_kernel::TargetChoice::Player(P1))),
                DecisionKind::ManaAbilities | DecisionKind::Pay { .. } => d.pay(vec![]),
                DecisionKind::Priority if d.game.stack_len() > 0 => d.answer(Response::Pass),
                DecisionKind::Priority => break,
                _ => {
                    let l = legal(&d);
                    d.answer(l[0].clone());
                }
            }
        }
        assert!(asked, "buyback asked");
        assert_eq!(d.game.life(P1), 19);
        let v = d.game.view(Audience::Omniscient);
        let in_hand = v.players[0].hand.iter().any(|x| d.game.chars(x.id).is_some_and(|c| c.name == "Buy Ping"));
        assert_eq!(in_hand, pay, "back to hand only if bought back");
        // 601.2f: the buyback cost was paid: all four Mountains, or only one.
        let untapped = legal(&d).iter().any(|r| matches!(r, Response::ActivateMana { .. }));
        assert_eq!(untapped, !pay, "{{3}} more paid when bought back");
    }
}

/// 702.170 Plot: a special action from the hand at sorcery timing (116: no stack; the player
/// keeps priority), the card exiled and plotted; cast from exile without paying its mana cost on
/// a later turn, during its owner's main phase while the stack is empty (702.170d).
/// "When this card becomes plotted" triggers from exile (Aloe Alchemist).
/// CR: 702.170a, 702.170b, 702.170d, 116.2
#[test]
fn plot() {
    let src = r#"(card "Plotter" (cost {3}{R}) (types instant)
  (spell (target t (players)) (damage this 3 t))
  (triggered (becomes-plotted _ (is this)) :zone exile (gain-life you 5))
  (keyword plot (cost {R})))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Mountain"], hand: vec!["Plotter"], ..Spec::default() },
        Spec::default(),
    );
    let o = d.find(P0, "Plotter", false);
    let act = legal(&d)
        .into_iter()
        .find(|r| matches!(r, Response::Activate { source, .. } if *source == o))
        .expect("plot offered in the main phase");
    d.answer(act);
    for _ in 0..20 {
        match d.pending() {
            DecisionKind::ManaAbilities | DecisionKind::Pay { .. } => d.pay(vec![]),
            _ => break,
        }
    }
    assert_eq!(d.game.stack_len(), 1, "no stack for the plot; its 'becomes plotted' trigger");
    assert!(matches!(d.pending(), DecisionKind::Priority), "the player keeps priority");
    d.answer(Response::Pass);
    d.answer(Response::Pass);
    assert_eq!(d.game.life(P0), 25, "when this card becomes plotted");
    let v = d.game.view(Audience::Omniscient);
    let plotted = v.exile.iter().find(|x| d.game.chars(x.id).is_some_and(|c| c.name == "Plotter")).expect("exiled").id;
    assert!(!legal(&d).contains(&Response::Cast(plotted)), "not the turn it was plotted");
    // The owner's next turn: not in combat (sorcery timing, though it's an instant), then in the
    // main phase, free.
    d.pass_until(|g| g.turn_number() == 3 && g.step() == Some(tcg_kernel::Step::BeginningOfCombat));
    assert!(!legal(&d).contains(&Response::Cast(plotted)), "only in a main phase");
    d.pass_until(|g| g.turn_number() == 3 && g.step() == Some(tcg_kernel::Step::PostcombatMain));
    assert!(legal(&d).contains(&Response::Cast(plotted)), "castable from exile");
    d.answer(Response::Cast(plotted));
    for _ in 0..30 {
        match d.pending() {
            DecisionKind::ChooseTarget { .. } => d.answer(Response::Target(tcg_kernel::TargetChoice::Player(P1))),
            DecisionKind::ManaAbilities | DecisionKind::Pay { .. } => d.pay(vec![]),
            DecisionKind::Priority if d.game.stack_len() > 0 => d.answer(Response::Pass),
            DecisionKind::Priority => break,
            _ => {
                let l = legal(&d);
                d.answer(l[0].clone());
            }
        }
    }
    assert_eq!(d.game.life(P1), 17, "cast without paying {{3}}{{R}}");
}

/// 120.3: "each creature that was dealt damage this turn" (by any source).
/// CR: 120.3
#[test]
fn damaged_this_turn() {
    let src = r#"(card "Ping One" (cost {0}) (types instant)
  (spell (target t (permanents creature)) (damage this 1 t)))
(card "Finish Them" (cost {0}) (types instant)
  (spell (destroy (permanents (and creature damaged-this-turn)))))
(card "Big Bear" (cost {0}) (types creature) (pt 4 4))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Big Bear", "Runeclaw Bear"],
            hand: vec!["Ping One", "Finish Them"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let big = d.find(P0, "Big Bear", true);
    cast_as(&mut d, "Ping One", tcg_kernel::CastFace::Front, Some(big));
    cast_as(&mut d, "Finish Them", tcg_kernel::CastFace::Front, None);
    let v = d.game.view(Audience::Omniscient);
    let alive = |n: &str| v.battlefield.iter().any(|o| d.game.chars(o.id).is_some_and(|c| c.name == n));
    assert!(!alive("Big Bear"), "dealt damage this turn: destroyed");
    assert!(alive("Runeclaw Bear"), "not dealt damage");
}

/// 702.66a Delve: each card exiled from the graveyard pays one generic mana of the total cost;
/// castable with too little mana when the graveyard makes up the rest.
/// CR: 702.66a, 702.66b
#[test]
fn delve() {
    let src = r#"(card "Delver Bolt" (cost {2}{U}) (types instant)
  (keyword delve)
  (spell (target t (players)) (damage this 3 t)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Island"],
            hand: vec!["Delver Bolt"],
            graveyard: vec!["Forest", "Forest"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let o = d.find(P0, "Delver Bolt", false);
    assert!(legal(&d).contains(&Response::Cast(o)), "castable with one land and two cards to delve");
    d.answer(Response::Cast(o));
    for _ in 0..30 {
        if let Some(r) = legal(&d).into_iter().find(|r| matches!(r, Response::Delve(_))) {
            d.answer(r);
            continue;
        }
        match d.pending() {
            DecisionKind::ChooseTarget { .. } => d.answer(Response::Target(tcg_kernel::TargetChoice::Player(P1))),
            DecisionKind::ManaAbilities => {
                let l = legal(&d);
                let r = l.iter().find(|r| matches!(r, Response::ActivateMana { .. })).unwrap_or(&Response::Done);
                d.answer(r.clone());
            }
            DecisionKind::Pay { .. } => {
                let l = legal(&d);
                let r = l.iter().find(|r| matches!(r, Response::Spend(_))).cloned().expect("spend the {U}");
                d.answer(r);
            }
            DecisionKind::Priority if d.game.stack_len() > 0 => d.answer(Response::Pass),
            DecisionKind::Priority => break,
            _ => {
                let l = legal(&d);
                d.answer(l[0].clone());
            }
        }
    }
    assert_eq!(d.game.life(P1), 17);
    let v = d.game.view(Audience::Omniscient);
    assert!(v.players[0].graveyard.iter().all(|x| d.game.chars(x.id).is_some_and(|c| c.name == "Delver Bolt")));
    assert_eq!(v.exile.len(), 2, "both Forests exiled");
}

/// Drives a cast to resolution: `cost` picks the casting-cost option, `optional` answers each
/// optional additional cost, `parts` pays cost choices.
fn cast_driving(d: &mut tcg_harness::Driver, name: &str, cost: Option<u32>, optional: u32, parts: Vec<Response>) {
    let o = d.find(P0, name, false);
    d.answer(Response::Cast(o));
    let mut parts = parts;
    for _ in 0..40 {
        match d.pending() {
            DecisionKind::ChooseNumber { reason: tcg_kernel::Reason::CastingCost, .. } if cost.is_some() => {
                d.answer(Response::Number(cost.unwrap()))
            }
            DecisionKind::ChooseNumber { reason: tcg_kernel::Reason::OptionalCost(_), .. } => {
                d.answer(Response::Number(optional))
            }
            DecisionKind::ManaAbilities | DecisionKind::Pay { .. } => d.pay(core::mem::take(&mut parts)),
            DecisionKind::Priority if d.game.stack_len() > 0 => d.answer(Response::Pass),
            DecisionKind::Priority => break,
            _ => {
                let l = legal(d);
                d.answer(l[0].clone());
            }
        }
    }
}

/// 702.109a Dash: cast for its dash cost, it has haste and returns to its owner's hand at the
/// beginning of the next end step.
/// CR: 702.109a
#[test]
fn dash() {
    let src = r#"(card "Dasher" (cost {3}{R}) (types creature) (pt 3 3) (keyword dash {R}))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Mountain"], hand: vec!["Dasher"], ..Spec::default() },
        Spec::default(),
    );
    cast_driving(&mut d, "Dasher", Some(1), 0, vec![]);
    let o = d.find(P0, "Dasher", true);
    assert!(d.game.chars(o).unwrap().has("haste"), "dashed: haste");
    d.pass_until(|g| g.step() == Some(tcg_kernel::Step::Cleanup) || g.turn_number() == 2);
    let v = d.game.view(Audience::Omniscient);
    assert!(v.players[0].hand.iter().any(|x| d.game.chars(x.id).is_some_and(|c| c.name == "Dasher")), "back to hand");
}

/// 702.175a Offspring: paid, a 1/1 token copy as it enters.
/// CR: 702.175a
#[test]
fn offspring() {
    let src = r#"(card "Breeder" (cost {1}{G}) (types creature) (pt 3 3) (keyword offspring {2}))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Forest"; 4], hand: vec!["Breeder"], ..Spec::default() },
        Spec::default(),
    );
    cast_driving(&mut d, "Breeder", None, 1, vec![]);
    let v = d.game.view(Audience::Omniscient);
    let mut pts: Vec<(Option<i32>, bool)> = v
        .battlefield
        .iter()
        .filter(|o| d.game.chars(o.id).is_some_and(|c| c.name == "Breeder"))
        .map(|o| (d.game.chars(o.id).unwrap().power, o.token))
        .collect();
    pts.sort();
    assert_eq!(pts, vec![(Some(1), true), (Some(3), false)]);
}

/// 702.166a Bargain: sacrificing an artifact, enchantment, or token as the spell is cast; then it
/// was bargained (702.166b).
/// CR: 702.166a, 702.166b, 601.2b
#[test]
fn bargain() {
    let src = r#"(card "Deal" (cost {0}) (types sorcery) (keyword bargain)
  (spell (if (holds this (cast-via bargain)) (draw you 2) :else (draw you 1))))
(card "Trinket" (cost {0}) (types artifact))"#;
    for pay in [0, 1] {
        let mut d = tcg_harness::scenario_with(
            cards(src),
            Spec { battlefield: vec!["Trinket"], hand: vec!["Deal"], ..Spec::default() },
            Spec::default(),
        );
        let t = d.find(P0, "Trinket", true);
        let before = d.game.view(Audience::Omniscient).players[0].hand.len();
        cast_driving(&mut d, "Deal", None, pay, vec![Response::Object(t)]);
        let v = d.game.view(Audience::Omniscient);
        assert_eq!(v.players[0].hand.len(), before - 1 + 1 + pay as usize, "bargained: one more card");
        let trinket = v.battlefield.iter().any(|o| d.game.chars(o.id).is_some_and(|c| c.name == "Trinket"));
        assert_eq!(trinket, pay == 0, "sacrificed only when bargained");
    }
    // "This spell costs {2} less to cast if it's bargained": castable with one land because it
    // can be bargained (601.2b; found by XMage's BargainTest: it was never castable).
    let src = r#"(card "Cheap Deal" (cost {2}{R}) (types sorcery) (keyword bargain)
  (static :zone stack :if (holds this (cast-via bargain)) (cost-reduction (is this) 2))
  (spell (draw you 1)))
(card "Trinket" (cost {0}) (types artifact))"#;
    let d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Trinket", "Mountain"], hand: vec!["Cheap Deal"], ..Spec::default() },
        Spec::default(),
    );
    let o = d.find(P0, "Cheap Deal", false);
    assert!(legal(&d).contains(&Response::Cast(o)), "castable bargained");
}

/// 303.4b: "enchanted" is what an Aura is attached to; a creature carrying only an Equipment
/// isn't enchanted (found documenting the predicate: Thran Golem got its bonus from an Equipment).
/// CR: 303.4b
#[test]
fn enchanted_means_an_aura() {
    let src = r#"(card "Golem" (cost {0}) (types creature) (pt 3 3)
  (static :if (holds this enchanted) (affect this (modify-pt 2 2))))
(card "Blade" (cost {0}) (types artifact) (subtypes equipment)
  (activated (cost {0}) (target t (permanents creature)) (attach this t)))
(card "Halo" (cost {0}) (types enchantment) (subtypes aura)
  (enchant creature))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Golem", "Blade"], hand: vec!["Halo"], ..Spec::default() },
        Spec::default(),
    );
    let golem = d.find(P0, "Golem", true);
    let blade = d.find(P0, "Blade", true);
    let act = legal(&d)
        .into_iter()
        .find(|r| matches!(r, Response::Activate { source, .. } if *source == blade))
        .expect("equip offered");
    d.answer(act);
    for _ in 0..20 {
        match d.pending() {
            DecisionKind::ChooseTarget { .. } => d.answer(Response::Target(tcg_kernel::TargetChoice::Object(golem))),
            DecisionKind::ManaAbilities | DecisionKind::Pay { .. } => d.pay(vec![]),
            DecisionKind::Priority if d.game.stack_len() > 0 => d.answer(Response::Pass),
            DecisionKind::Priority => break,
            _ => {
                let l = legal(&d);
                d.answer(l[0].clone());
            }
        }
    }
    assert_eq!(d.game.chars(golem).unwrap().power, Some(3), "equipped only: not enchanted");
    cast_as(&mut d, "Halo", tcg_kernel::CastFace::Front, Some(golem));
    assert_eq!(d.game.chars(golem).unwrap().power, Some(5), "an Aura attached: enchanted");
}

/// 302.6: a creature can't pay {T} or attack unless its controller has controlled it continuously
/// since their most recent turn began: one played on your turn is still summoning sick during the
/// next player's turn (it was judged by the current turn alone; found documenting `(tap)`).
/// CR: 302.6
#[test]
fn summoning_sickness_lasts_until_your_next_turn() {
    let src = r#"(card "Mana Elf" (cost {0}) (types creature) (pt 1 1)
  (activated (cost (tap)) (add-mana you {G})))"#;
    let mut d =
        tcg_harness::scenario_with(cards(src), Spec { hand: vec!["Mana Elf"], ..Spec::default() }, Spec::default());
    cast_as(&mut d, "Mana Elf", tcg_kernel::CastFace::Front, None);
    let elf = d.find(P0, "Mana Elf", true);
    let can_tap = |d: &tcg_harness::Driver| {
        legal(d).iter().any(|r| matches!(r, Response::ActivateMana { source, .. } if *source == elf))
    };
    assert!(!can_tap(&d), "the turn it was played");
    // The next player's turn: P0 has priority, and the Elf is still summoning sick.
    let mut seen = false;
    for _ in 0..200 {
        let Some(p) = d.game.pending() else { break };
        if d.game.turn_number() == 3 {
            break;
        }
        if d.game.turn_number() == 2 && p.decider == P0 && matches!(p.kind, DecisionKind::Priority) {
            seen = true;
            assert!(!can_tap(&d), "P1's turn: not controlled since P0's most recent turn began");
        }
        let l = legal(&d);
        let r = if l.contains(&Response::Pass) { Response::Pass } else { l[0].clone() };
        d.answer(r);
    }
    assert!(seen, "P0 had priority during P1's turn");
    d.pass_until(|g| g.turn_number() == 3 && g.step() == Some(tcg_kernel::Step::PrecombatMain));
    assert!(can_tap(&d), "P0's next turn");
}

/// 601.3e: "cast instant and sorcery spells from the top of your library" lets an Adventure
/// (a sorcery) be cast from the top, and only as that Adventure (Melek; found by XMage).
/// CR: 601.3e, 716.3
#[test]
fn play_from_top_judges_the_face_cast() {
    let src = r#"(card "Top Caster" (cost {0}) (types creature) (pt 1 1)
  (static (affect you (play-from-top (or instant sorcery)))))
(card "Pair" (cost {1}{G}) (types creature) (pt 1 3)
  (adventure "Treats" (cost {G}) (types sorcery) (subtypes adventure) (spell (gain-life you 2))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec {
            battlefield: vec!["Top Caster", "Forest", "Forest"],
            library: Some(vec!["Pair"; 30]),
            ..Spec::default()
        },
        Spec::default(),
    );
    // The copy on top of the library (the others in hand can be cast either way).
    let hand: Vec<_> = d.game.view(Audience::Omniscient).players[0].hand.iter().map(|o| o.id).collect();
    let l = legal(&d);
    let pair = l
        .iter()
        .find_map(|r| match r {
            Response::Cast(o) if !hand.contains(o) && d.game.chars(*o).is_some_and(|c| c.name == "Pair") => Some(*o),
            _ => None,
        })
        .expect("the top card is castable through its Adventure");
    d.answer(Response::Cast(pair));
    let ways = match d.game.decision_context() {
        Some(tcg_kernel::DecisionContext::Cast { faces, .. }) => faces.to_vec(),
        _ => Vec::new(),
    };
    assert!(
        ways.is_empty() || ways.iter().all(|f| *f == tcg_kernel::CastFace::Adventure),
        "only as the Adventure: {ways:?}"
    );
}

/// 118.9: an alternative cost given by a static ability ("you may discard a Plains card rather than
/// pay this spell's mana cost") binds nothing in the spell: its discard was written into the
/// spell's first binding, its target, and the spell fizzled (Abolish; found by XMage).
/// CR: 118.9, 601.2h
#[test]
fn alternative_cost_binding_stays_out_of_the_spell() {
    let src = r#"(card "Free Shatter" (cost {5}) (types instant)
  (static :zone any (affect you (alternative-cost (is this) (cost (discard _ (cards-in you hand (subtype plains)))))))
  (spell (target t (permanents artifact)) (destroy t)))
(card "Trinket" (cost {0}) (types artifact))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { hand: vec!["Free Shatter", "Plains"], ..Spec::default() },
        Spec { battlefield: vec!["Trinket"], ..Spec::default() },
    );
    let trinket = d.find(P1, "Trinket", true);
    let plains = d.find(P0, "Plains", false);
    let o = d.find(P0, "Free Shatter", false);
    d.answer(Response::Cast(o));
    for _ in 0..30 {
        match d.pending() {
            DecisionKind::ChooseNumber { reason: tcg_kernel::Reason::CastingCost, max, .. } => {
                d.answer(Response::Number(max))
            }
            DecisionKind::ChooseTarget { .. } => d.answer(Response::Target(tcg_kernel::TargetChoice::Object(trinket))),
            DecisionKind::ManaAbilities | DecisionKind::Pay { .. } => d.pay(vec![Response::Object(plains)]),
            DecisionKind::Priority if d.game.stack_len() > 0 => d.answer(Response::Pass),
            DecisionKind::Priority => break,
            _ => {
                let l = legal(&d);
                d.answer(l[0].clone());
            }
        }
    }
    let v = d.game.view(Audience::Omniscient);
    assert!(!v.battlefield.iter().any(|x| x.id == trinket), "the target was destroyed");
}

/// 702.29c: "When you cycle this card" triggers from the zone the card ends up in (the
/// graveyard); it never fired from there (Nimble Obstructionist; found by XMage).
/// CR: 702.29c
#[test]
fn cycle_trigger_from_the_graveyard() {
    let src = r#"(card "Cycler" (cost {5}) (types creature) (pt 1 1)
  (keyword cycling {0})
  (triggered (cycles _ (is this)) :zone graveyard (gain-life you 3)))"#;
    let mut d =
        tcg_harness::scenario_with(cards(src), Spec { hand: vec!["Cycler"], ..Spec::default() }, Spec::default());
    let o = d.find(P0, "Cycler", false);
    let act = legal(&d)
        .into_iter()
        .find(|r| matches!(r, Response::Activate { source, .. } if *source == o))
        .expect("cycling offered");
    d.answer(act);
    for _ in 0..30 {
        match d.pending() {
            DecisionKind::ManaAbilities | DecisionKind::Pay { .. } => d.pay(vec![Response::Object(o)]),
            DecisionKind::Priority if d.game.stack_len() > 0 => d.answer(Response::Pass),
            DecisionKind::Priority => break,
            _ => {
                let l = legal(&d);
                d.answer(l[0].clone());
            }
        }
    }
    assert_eq!(d.game.life(P0), 23, "the cycle trigger resolved");
}

/// 701.6a, 115.1: an activated ability on the stack can be targeted and countered ("counter target
/// activated or triggered ability you don't control"; Nimble Obstructionist, found by XMage).
/// CR: 701.6a, 115.1
#[test]
fn counter_target_ability_on_the_stack() {
    let src = r#"(card "Pinger" (cost {0}) (types creature) (pt 1 1)
  (activated (cost (tap)) (target p (players)) (damage this 1 p)))
(card "Stifler" (cost {0}) (types instant)
  (spell (target a (abilities (not (controlled-by you)))) (counter a)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { library: Some(vec!["Stifler"; 30]), ..Spec::default() },
        Spec { battlefield: vec!["Pinger"], ..Spec::default() },
    );
    d.pass_until(|g| g.turn_number() == 2 && g.step() == Some(tcg_kernel::Step::PrecombatMain));
    let pinger = d.find(P1, "Pinger", true);
    let act = legal(&d)
        .into_iter()
        .find(|r| matches!(r, Response::Activate { source, .. } if *source == pinger))
        .expect("ping offered");
    d.answer(act);
    for _ in 0..10 {
        match d.pending() {
            DecisionKind::ChooseTarget { .. } => d.answer(Response::Target(tcg_kernel::TargetChoice::Player(P0))),
            DecisionKind::ManaAbilities | DecisionKind::Pay { .. } => d.pay(vec![]),
            _ => break,
        }
    }
    assert_eq!(d.game.stack_len(), 1, "the ping is on the stack");
    d.answer(Response::Pass);
    let stifler = d.find(P0, "Stifler", false);
    assert!(legal(&d).contains(&Response::Cast(stifler)), "an ability on the stack is a legal target");
}

/// 508.4, 508.8: a creature put onto the battlefield attacking when no creature was declared as an
/// attacker is attacking: the declare blockers and combat damage steps happen, and it deals its
/// damage (it never joined combat: Meandering Towershell, found by XMage).
/// CR: 508.4, 508.8
#[test]
fn put_onto_the_battlefield_attacking_with_no_attackers_declared() {
    let src = r#"(card "Reinforce" (cost {0}) (types instant)
  (spell (target c (cards-in you graveyard creature)) (move c :to battlefield :under you :tapped :attacking)))
(card "Bruiser" (cost {9}) (types creature) (pt 3 3))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { library: Some(vec!["Reinforce"; 30]), graveyard: vec!["Bruiser"], ..Spec::default() },
        Spec::default(),
    );
    d.pass_until(|g| g.turn_number() == 3 && g.step() == Some(tcg_kernel::Step::DeclareAttackers));
    assert!(matches!(d.pending(), DecisionKind::Priority), "priority in the declare attackers step");
    let bruiser = d.game.view(Audience::Omniscient).players[0].graveyard[0].id;
    d.cast(P0, "Reinforce", &[tcg_kernel::TargetChoice::Object(bruiser)], vec![]);
    d.pass_until(|g| g.turn_number() == 4);
    assert_eq!(d.game.life(P1), 17, "the creature dealt combat damage");
}

/// 119.4, 601.2h: a cost paid while resolving reads the program's bindings: `(pay-life n)` pays
/// the n chosen (it paid 0: Minion of the Wastes, found by XMage).
/// CR: 119.4
#[test]
fn resolution_cost_reads_the_programs_bindings() {
    let src = r#"(card "Toll" (cost {0}) (types sorcery)
  (spell (choose-number n :by you :max 5) (pay (cost (pay-life n)) :by you)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { library: Some(vec!["Toll"; 30]), ..Spec::default() },
        Spec::default(),
    );
    d.pass_until(|g| g.turn_number() == 3 && g.step() == Some(tcg_kernel::Step::PrecombatMain));
    d.cast(P0, "Toll", &[], vec![]);
    for _ in 0..20 {
        match d.pending() {
            DecisionKind::ChooseNumber { .. } => d.answer(Response::Number(3)),
            DecisionKind::YesNo { .. } => d.answer(Response::Bool(true)),
            DecisionKind::Pay { .. } | DecisionKind::ManaAbilities => d.pay(vec![]),
            DecisionKind::Priority if d.game.stack_len() > 0 => d.answer(Response::Pass),
            _ => break,
        }
    }
    assert_eq!(d.game.life(P0), 17, "three life paid");
}

/// 202.3e: on the stack, a spell's mana value counts the X chosen (it counted 0).
/// CR: 202.3e
#[test]
fn x_counts_in_the_mana_value_on_the_stack() {
    let src = r#"(card "Surge" (cost {X}) (types instant) (spell (gain-life you 1)))
(card "Gate" (cost {0}) (types instant) (spell (target s (spells (mana-value >= 3))) (counter s)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { hand: vec!["Surge"], battlefield: vec!["Mountain", "Mountain", "Mountain"], ..Spec::default() },
        Spec { library: Some(vec!["Gate"; 30]), ..Spec::default() },
    );
    let surge = d.find(P0, "Surge", false);
    d.answer(Response::Cast(surge));
    for _ in 0..20 {
        match d.pending() {
            DecisionKind::ChooseNumber { .. } => d.answer(Response::Number(3)),
            DecisionKind::Pay { .. } | DecisionKind::ManaAbilities => d.pay(vec![]),
            _ => break,
        }
    }
    assert_eq!(d.game.stack_len(), 1, "Surge is on the stack");
    d.answer(Response::Pass);
    let gate = d.find(P1, "Gate", false);
    assert!(legal(&d).contains(&Response::Cast(gate)), "Surge (X = 3) has mana value 3");
}

/// `(this-turn PATTERN :total EXPR)`: "the total mana value of other spells you've cast this turn"
/// (Call Forth the Tempest): a spell that has resolved counts with the X it was cast with (202.3e,
/// as the event found it, 608.2i); the spell itself doesn't; an opponent's spell doesn't.
/// CR: 608.2i, 202.3e
#[test]
fn total_mana_value_of_spells_cast_this_turn() {
    let src = r#"(card "Surge" (cost {X}) (types instant) (spell (gain-life you 1)))
(card "Spark" (cost {R}) (types instant) (spell (gain-life you 1)))
(card "Tally" (cost {0}) (types instant)
  (spell (gain-life you (this-turn (casts s (not (is this)) :by you) :total (mana-value s)))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { hand: vec!["Surge", "Spark", "Tally"], battlefield: vec!["Mountain"; 4], ..Spec::default() },
        Spec::default(),
    );
    let surge = d.find(P0, "Surge", false);
    d.answer(Response::Cast(surge));
    for _ in 0..20 {
        match d.pending() {
            DecisionKind::ChooseNumber { .. } => d.answer(Response::Number(3)),
            DecisionKind::Pay { .. } | DecisionKind::ManaAbilities => d.pay(vec![]),
            _ => break,
        }
    }
    settle(&mut d);
    d.cast(P0, "Spark", &[], vec![]);
    settle(&mut d);
    assert_eq!(d.game.life(P0), 22, "Surge and Spark resolved");
    d.cast(P0, "Tally", &[], vec![]);
    settle(&mut d);
    assert_eq!(d.game.life(P0), 26, "3 (Surge, X = 3) + 1 (Spark), Tally's own 0 not counted either way");
}

/// 605.1a: an ability whose effect moves a card to or from a library isn't a mana ability, though
/// it adds mana: it uses the stack (it was resolved at once).
/// CR: 605.1a
#[test]
fn drawing_makes_an_ability_not_a_mana_ability() {
    let src = r#"(card "Seer Elf" (cost {G}) (types creature) (pt 1 1)
  (activated (cost (tap)) (add-mana you {G}) (draw you 1)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Seer Elf"], ..Spec::default() },
        Spec::default(),
    );
    d.pass_until(|g| g.turn_number() == 3 && g.step() == Some(tcg_kernel::Step::PrecombatMain));
    let elf = d.find(P0, "Seer Elf", true);
    d.activate(elf);
    d.pay(vec![]);
    assert_eq!(d.game.stack_len(), 1, "the ability is on the stack");
}

/// 613.1f, 603.2: a triggered ability granted until end of turn by a resolved spell triggers for
/// the creature that has it (Arm with Aether; found by XMage).
/// CR: 603.2, 611.2a
#[test]
fn trigger_granted_by_a_resolved_spell_fires() {
    let src = r#"(card "Arm" (cost {0}) (types sorcery)
  (spell (effect :end-of-turn (affect (permanents (and creature (controlled-by you)))
    (add-ability (triggered (dealt-damage :source (_ (is this)) :to-player (_ (opponents))) (gain-life you 5)))))))
(card "Pinger" (cost {0}) (types creature) (pt 1 1)
  (activated (cost (tap)) (target t (players)) (damage this 1 t)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { library: Some(vec!["Arm"; 30]), battlefield: vec!["Pinger"], ..Spec::default() },
        Spec::default(),
    );
    d.pass_until(|g| g.turn_number() == 3 && g.step() == Some(tcg_kernel::Step::PrecombatMain));
    d.cast(P0, "Arm", &[], vec![]);
    d.answer(Response::Pass);
    d.answer(Response::Pass);
    assert_eq!(d.game.stack_len(), 0, "Arm resolved");
    let pinger = d.find(P0, "Pinger", true);
    d.activate(pinger);
    d.answer(Response::Target(tcg_kernel::TargetChoice::Player(P1)));
    d.pay(vec![]);
    for _ in 0..10 {
        match d.pending() {
            DecisionKind::Priority if d.game.stack_len() > 0 => d.answer(Response::Pass),
            DecisionKind::YesNo { .. } => d.answer(Response::Bool(true)),
            _ => break,
        }
    }
    assert_eq!(d.game.life(P1), 19);
    assert_eq!(d.game.life(P0), 25, "the granted trigger resolved");
}

/// 107.4e, 601.2f: a generic cost reduction beyond the generic part reduces monocolored hybrid
/// symbols paid with generic mana (Reaper King ruling 2008-05-01; found by XMage): {2/W}{2/U}
/// with {3} of reduction costs {1}, payable by any mana.
/// CR: 107.4e, 601.2f
#[test]
fn reduction_reaches_monocolored_hybrid_paid_as_generic() {
    let src = r#"(card "Twin Twobrid" (cost {2/W}{2/U}) (types artifact))
(card "Discounter" (cost {0}) (types artifact)
  (static (cost-reduction (and artifact (not (is this))) 3)))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { hand: vec!["Twin Twobrid"], battlefield: vec!["Discounter", "Mountain"], ..Spec::default() },
        Spec::default(),
    );
    let o = d.find(P0, "Twin Twobrid", false);
    assert!(legal(&d).contains(&Response::Cast(o)), "castable with one Mountain");
    d.answer(Response::Cast(o));
    d.pay(vec![]);
    assert_eq!(d.game.stack_len(), 1, "cast for {{1}}");
    let mountain = d.find(P0, "Mountain", true);
    assert!(
        d.game.view(Audience::Omniscient).battlefield.iter().any(|x| x.id == mountain && x.tapped),
        "the Mountain paid it"
    );
}

/// An Aura put onto the battlefield attached to something it can't legally enchant doesn't
/// enter: it stays where it was (303.4i), as Unfinished Business and Flickerform's rulings say.
/// One that can enchant it is attached.
/// CR: 303.4i, 303.4f
#[test]
fn an_aura_put_onto_an_illegal_object_stays_where_it_is() {
    let src = r#"(card "Return Aura" (cost {0}) (types sorcery)
  (spell
    (target a (cards-in you graveyard (subtype aura)))
    (target c (permanents creature))
    (move a :to battlefield :attached-to c)))"#;
    let run = |aura: &'static str| {
        let mut d = tcg_harness::scenario_with(
            cards(src),
            Spec {
                battlefield: vec!["Runeclaw Bear"],
                hand: vec!["Return Aura"],
                graveyard: vec![aura],
                ..Spec::default()
            },
            Spec::default(),
        );
        let bear = d.find(P0, "Runeclaw Bear", true);
        let card = d.find(P0, "Return Aura", false);
        d.answer(Response::Cast(card));
        let DecisionKind::ChooseTarget { among, .. } = d.pending() else { panic!("{:?}", d.pending()) };
        let a = among[0];
        d.answer(Response::Target(a));
        d.answer(Response::Target(tcg_kernel::TargetChoice::Object(bear)));
        d.pay(vec![]);
        d.pass_until(|g| g.stack_len() == 0);
        let v = d.game.view(Audience::Omniscient);
        let in_graveyard = v.players[0]
            .graveyard
            .iter()
            .any(|o| o.card.and_then(|c| d.game.db().get(c)).is_some_and(|x| x.name == aura));
        let attached = v.battlefield.iter().any(|o| {
            o.card.and_then(|c| d.game.db().get(c)).is_some_and(|x| x.name == aura) && o.attached == Some(bear)
        });
        // Whether it entered the battlefield at all (not entered, then put into the graveyard by
        // 704.5m).
        let entered = d.game.log().iter().any(|e| {
            matches!(
                e.env.event,
                tcg_kernel::Event::Move { from: tcg_kernel::Zone::Graveyard, to: tcg_kernel::Zone::Battlefield, .. }
            )
        });
        (in_graveyard, attached, entered)
    };
    assert_eq!(run("Wild Growth"), (true, false, false), "enchant land: it stays in the graveyard");
    assert_eq!(run("Holy Strength"), (false, true, true), "enchant creature: attached");
}

/// Turn history reads a permanent that entered and has since left as it last existed: Memnite
/// enters, then dies, and Saddled Rimestag still sees "another creature entered under your
/// control this turn" (Armory Mice's ruling: they don't need to remain on the battlefield).
/// CR: 608.2h, 603.10a
#[test]
fn turn_history_counts_an_entered_permanent_that_left() {
    let mut d = tcg_harness::scenario(
        Spec { battlefield: vec!["Mountain", "Saddled Rimestag"], hand: vec!["Memnite", "Shock"], ..Spec::default() },
        Spec::default(),
    );
    let rimestag = d.find(P0, "Saddled Rimestag", true);
    d.cast(P0, "Memnite", &[], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let memnite = d.find(P0, "Memnite", true);
    d.cast(P0, "Shock", &[tcg_kernel::TargetChoice::Object(memnite)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    assert!(d.game.view(Audience::Omniscient).battlefield.iter().all(|o| o.id != memnite), "Memnite died");
    let c = d.game.chars(rimestag).unwrap();
    assert_eq!((c.power, c.toughness), (Some(4), Some(4)));
}

/// An ability granted inline by a resolved spell lasts as long as its effect, past the turn in
/// which the spell's last known information was kept (Cosima's "it gains …", found by XMage).
/// CR: 611.2c, 608.2h
#[test]
fn an_inline_grant_outlives_its_sources_turn() {
    let src = r#"(card "Upkeep Gift" (cost {0}) (types sorcery)
  (spell
    (target t (permanents creature))
    (effect :forever
      (affect t (add-ability (triggered (step-begins upkeep :of you) (gain-life you 1)))))))"#;
    let mut d = tcg_harness::scenario_with(
        cards(src),
        Spec { battlefield: vec!["Runeclaw Bear"], hand: vec!["Upkeep Gift"], ..Spec::default() },
        Spec::default(),
    );
    let bear = d.find(P0, "Runeclaw Bear", true);
    d.cast(P0, "Upkeep Gift", &[tcg_kernel::TargetChoice::Object(bear)], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    d.pass_until(|g| g.turn_number() == 3 && g.step() == Some(tcg_kernel::Step::PrecombatMain));
    assert_eq!(d.game.view(Audience::Omniscient).players[0].life, 21, "the granted trigger on turn 3");
}

/// Turn history judges a permanent as it entered: under Ashaya, Soul of the Wild, Memnite and
/// Armory Mice enter as lands, so the Mice's celebration (two nonland permanents entered this
/// turn) doesn't apply (XMage's CelebrationTest::testContinuousModifier1).
/// CR: 608.2h, 613.1d
#[test]
fn turn_history_judges_a_permanent_as_it_entered() {
    let mut d = tcg_harness::scenario(
        Spec {
            battlefield: vec!["Plains", "Plains", "Ashaya, Soul of the Wild"],
            hand: vec!["Memnite", "Armory Mice"],
            ..Spec::default()
        },
        Spec::default(),
    );
    d.cast(P0, "Memnite", &[], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    d.cast(P0, "Armory Mice", &[], vec![]);
    d.pass_until(|g| g.stack_len() == 0);
    let mice = d.find(P0, "Armory Mice", true);
    let c = d.game.chars(mice).unwrap();
    assert_eq!((c.power, c.toughness), (Some(3), Some(1)), "both entered as lands");
}

/// Castability judges a card as the spell it would become (601.2a, 601.2c): Murder isn't
/// offered when the only creature has protection from spells (Emrakul, the World Anew), and
/// Savvy Trader's "spells you cast from anywhere other than your hand cost {1} less" doesn't
/// make a card in hand affordable.
/// CR: 601.2a, 601.2c, 601.2f, 702.16b
#[test]
fn castability_judges_the_card_as_a_spell() {
    let d = tcg_harness::scenario(
        Spec { battlefield: vec!["Swamp"; 3], hand: vec!["Murder"], ..Spec::default() },
        Spec { battlefield: vec!["Emrakul, the World Anew"], ..Spec::default() },
    );
    let murder = d.find(P0, "Murder", false);
    assert!(!legal(&d).contains(&Response::Cast(murder)), "no legal target: protection from spells");
    let d = tcg_harness::scenario(
        Spec {
            battlefield: vec!["Mountain", "Mountain", "Mountain", "Savvy Trader"],
            hand: vec!["Hill Giant"],
            ..Spec::default()
        },
        Spec::default(),
    );
    let giant = d.find(P0, "Hill Giant", false);
    assert!(!legal(&d).contains(&Response::Cast(giant)), "{{3}}{{R}} from hand: no reduction");
}
