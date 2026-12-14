//! The simulator session: games start from deck lists, every legal response has a label, and
//! a replay file reproduces the game exactly.

use tcg_play::{Pool, Session};

fn pool() -> Pool {
    Pool::from_bundle(&tcg_play::bundle(&tcg_harness::repo_root())).expect("pool")
}

/// The session's random deck, its JSON string read back (a card named with quotes, Henzie "Toolbox"
/// Torre, came through escaped and wasn't found).
fn deck(s: &mut Session, seed: u64) -> String {
    let r = s.command(&format!("random-deck {seed}"));
    let start = r.find("\"deck\":\"").unwrap() + 8;
    let mut out = String::new();
    let mut chars = r[start..r.len() - 2].chars();
    while let Some(c) = chars.next() {
        match (c, c == '\\') {
            (_, true) => match chars.next() {
                Some('n') => out.push('\n'),
                Some(e) => out.push(e),
                None => {}
            },
            (c, false) => out.push(c),
        }
    }
    out
}

/// A random deck of the bench's frozen pool: adding cards doesn't change it.
fn frozen_deck(pool: &Pool, seed: u64) -> String {
    let text = std::fs::read_to_string(tcg_harness::repo_root().join("scripts/bench-pool.txt")).unwrap();
    let names: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).collect();
    let cards = tcg_harness::pool_of(&pool.db, &names).expect("the frozen pool");
    let limits = tcg_kernel::Limits::default();
    let setup = tcg_harness::random_setup_among(&pool.db, &cards, seed, limits, 2, tcg_kernel::Options::default());
    let name = |c: &tcg_kernel::CardId| format!("1 {}", pool.db.get(*c).unwrap().name);
    setup.players[0].deck.iter().map(name).collect::<Vec<_>>().join("\n")
}

#[test]
fn a_game_plays_and_replays() {
    let mut s = Session::new(pool());
    let (d0, d1) = (deck(&mut s, 1), deck(&mut s, 2));
    let r = s.command(&format!("new 42\n{d0}\n---\n{d1}"));
    assert!(r.contains("\"pending\""), "{r}");
    // The page sends the answer index followed by the view it shows.
    let r = s.command("respond 0 -");
    assert!(!r.contains("\"error\""), "{r}");
    let r = s.command("respond 0 all");
    assert!(!r.contains("\"error\""), "{r}");
    let mut last = String::new();
    for _ in 0..60 {
        last = s.command("agent 10");
        assert!(!last.contains("\"error\""), "{last}");
        assert!(!last.contains("\"label\":\"\""), "a response without a label");
    }
    let replay = s.replay_text();
    let mut s2 = Session::new(pool());
    s2.load_replay(&replay).expect("replays");
    assert_eq!(s2.state("all").unwrap(), s.state("all").unwrap(), "same game");
    let _ = last;
}

/// Four seats (the engine is n-player): the state lists four players, each seat's view is its own
/// (`pN`), the game plays, and its replay (version 2, four deck lists) reproduces it.
#[test]
fn a_four_player_game_plays_and_replays() {
    let mut s = Session::new(pool());
    let decks: Vec<String> = (1..=4).map(|k| deck(&mut s, k)).collect();
    let r = s.command(&format!("new 7\n{}", decks.join("\n---\n")));
    assert!(r.contains("\"pending\""), "{r}");
    let st = s.state("all").unwrap();
    assert_eq!(st.matches("\"life\":").count(), 4, "four players: {st}");
    for p in 1..=4 {
        let v = s.state(&format!("p{p}")).unwrap();
        assert!(!v.contains("\"error\""), "p{p}: {v}");
    }
    for _ in 0..120 {
        let r = s.command("agent 10");
        assert!(!r.contains("\"error\""), "{r}");
    }
    let replay = s.replay_text();
    assert!(replay.starts_with("tcg-replay 2\n") && replay.contains("\ndeck3\n"), "{replay}");
    let mut s2 = Session::new(pool());
    s2.load_replay(&replay).expect("replays");
    assert_eq!(s2.state("all").unwrap(), s.state("all").unwrap(), "same game");
    // A two-player game is still version 1 (every saved game's reader keeps working).
    s.command(&format!("new 7\n{}\n---\n{}", decks[0], decks[1]));
    assert!(s.replay_text().starts_with("tcg-replay 1\n"));
}

/// Auto-pay pays the colors a spell needs: with a player who casts whatever they can, auto-pay
/// never stops in the middle of a payment while a mana ability could still be activated.
#[test]
fn auto_pay_pays_colors() {
    let cards = pool();
    let mut s = Session::new(pool());
    // (More games than when the decks came from the whole pool: these don't change with it.)
    for seed in 1..9u64 {
        let (d0, d1) = (frozen_deck(&cards, seed * 10), frozen_deck(&cards, seed * 10 + 1));
        s.command(&format!("new {seed}\n{d0}\n---\n{d1}"));
        let mut casts = 0;
        for _ in 0..400 {
            let st = s.command("state");
            if st.contains("\"pending\":null") {
                break;
            }
            // The first option that plays, casts or attacks; else the first pass or done.
            let opts: Vec<&str> = st.split("{\"i\":").skip(1).collect();
            let index = |pred: &dyn Fn(&str) -> bool| {
                opts.iter().find(|o| pred(o)).map(|o| o.split(',').next().unwrap().to_string())
            };
            let pick = index(&|o| o.contains("\"cat\":\"play\"") || o.contains("\"cat\":\"cast\""))
                .or_else(|| index(&|o| o.contains("\"cat\":\"attack\"") || o.contains("\"cat\":\"pick\"")))
                .or_else(|| index(&|o| o.contains("\"cat\":\"pass\"") || o.contains("\"cat\":\"done\"")))
                .unwrap_or_else(|| "0".into());
            if opts.iter().any(|o| o.starts_with(&format!("{pick},")) && o.contains("\"cat\":\"cast\"")) {
                casts += 1;
            }
            let r = s.command(&format!("respond {pick} -"));
            assert!(!r.contains("\"error\""), "{r}");
            let r = s.command("auto 1 1");
            // Auto-pay may stop in a payment only when no mana ability is left to activate.
            // Auto-pay may stop only when no remaining source makes a color still owed (the
            // payment can't finish: the player cancels), or at a Phyrexian symbol (mana or 2
            // life is the player's choice, 107.4f).
            let owed = r.split("\"owed\":\"").nth(1).and_then(|x| x.split('"').next()).unwrap_or("");
            // (Not a source whose cost asks what to tap, sacrifice, …: that choice is the player's.)
            let asks = |o: &&str| o.contains(", Tap an untapped") || o.contains(", Sacrifice a");
            let mana_labels: Vec<&str> =
                r.split("{\"i\":").filter(|o| o.contains("\"cat\":\"mana\"") && !asks(o)).collect();
            let decider: usize =
                r.split("\"decider\":").nth(1).and_then(|x| x.split(',').next()?.parse().ok()).unwrap_or(0);
            let floating: Vec<usize> = r
                .split("\"pool\":[")
                .nth(decider + 1)
                .and_then(|x| x.split(']').next())
                .map_or(Vec::new(), |x| x.split(',').filter_map(|n| n.parse().ok()).collect());
            // (`owed` doesn't take the pool off: a color already floating isn't needed.)
            let helps = ['W', 'U', 'B', 'R', 'G'].iter().enumerate().any(|(i, c)| {
                owed.matches(&format!("{{{c}}}")).count() > floating.get(i).copied().unwrap_or(0)
                    && mana_labels.iter().any(|l| l.contains(&format!("{{{c}}}")) || l.contains("any color"))
            });
            // Nor when all that's left can't make the total owed (the sources' own costs taken off):
            // it doesn't sacrifice a creature to Phyrexian Tower unasked.
            let symbols = |s: &str| -> u32 {
                s.split('{').skip(1).map(|x| x.split('}').next().unwrap_or("").parse().unwrap_or(1)).sum()
            };
            let left: u32 = mana_labels
                .iter()
                .map(|l| {
                    let label = l.split("\"label\":\"").nth(1).and_then(|x| x.split('"').next()).unwrap_or("");
                    let (cost, add) = label.split_once(": Add ").unwrap_or(("", "any color"));
                    let made = if add.contains("{") && !add.contains(" for each") { symbols(add) } else { 99 };
                    // ({T} counts one in `symbols`.)
                    made.saturating_sub(symbols(cost).saturating_sub(u32::from(cost.contains("{T}"))))
                })
                .sum();
            let pool = floating.iter().sum::<usize>() as u32;
            // Nor when a color owed has fewer sources that can make it than symbols ({1}{R}{R}{R}
            // with two lands making {R}): auto-pay plans the whole payment and, finding none, taps
            // nothing (the player pays). A source counts once per symbol it can make.
            let color_short = ['W', 'U', 'B', 'R', 'G'].iter().enumerate().any(|(i, c)| {
                let sources =
                    mana_labels.iter().filter(|l| l.contains(&format!("{{{c}}}")) || l.contains("any color")).count();
                owed.matches(&format!("{{{c}}}")).count() > floating.get(i).copied().unwrap_or(0) + sources
            });
            let short = pool + left < symbols(owed) || color_short;
            if r.contains("\"paying\":true")
                && !r.contains("Pay 2 life for")
                && !short
                && (helps || !owed.contains(['W', 'U', 'B', 'R', 'G']))
            {
                assert!(!r.contains("\"cat\":\"mana\""), "auto-pay stopped with mana available (seed {seed}): {r}");
                // A cost choice (which creature to sacrifice, …) is the player's, not auto-pay's.
                assert!(
                    r.contains("\"type\":\"mana\"")
                        || r.contains("\"type\":\"pay\"")
                        || r.contains("for the cost")
                        || r.contains("for its cost"),
                    "auto-pay stopped at a question (seed {seed}): {r}"
                );
            }
        }
        assert!(casts > 0, "seed {seed}: nothing was cast");
    }
}

/// Auto-pay pays a hybrid symbol with one of its colors, not with the colorless mana it tapped
/// first, and chooses that color of a source that makes several (a watch mode report, 2026-11-24:
/// Dawnglow Infusion was cancelled every turn).
/// CR: 107.4e
#[test]
fn auto_pay_pays_hybrid_symbols() {
    let mut s = Session::new(pool());
    let deck = "14 Nephalia Drownyard\n13 Deathcap Glade\n13 Dawnglow Infusion";
    let (mut casts, mut beside_colorless) = (0, 0);
    for seed in 1..4u64 {
        s.command(&format!("new {seed}\n{deck}\n---\n{deck}"));
        for _ in 0..200 {
            let st = s.command("state");
            if st.contains("\"pending\":null") {
                break;
            }
            let opts: Vec<&str> = st.split("{\"i\":").skip(1).collect();
            let index = |pred: &dyn Fn(&str) -> bool| {
                opts.iter().find(|o| pred(o)).map(|o| o.split(',').next().unwrap().to_string())
            };
            let pick = index(&|o| o.contains("\"cat\":\"play\""))
                .or_else(|| index(&|o| o.contains("\"cat\":\"cast\"")))
                .or_else(|| index(&|o| o.contains("\"cat\":\"pass\"") || o.contains("\"cat\":\"done\"")))
                .unwrap_or_else(|| "0".into());
            if opts.iter().any(|o| o.starts_with(&format!("{pick},")) && o.contains("Cast Dawnglow Infusion")) {
                casts += 1;
                beside_colorless += u32::from(st.contains("Nephalia Drownyard: {T}: Add {C}"));
            }
            s.command(&format!("respond {pick} -"));
            let r = s.command("auto 1 1");
            // (X is asked before anything is paid.)
            assert!(!r.contains("\"paying\":true") || r.contains("Choose X"), "auto-pay stopped (seed {seed}): {r}");
        }
    }
    assert!(casts > 0 && beside_colorless > 0, "{casts} casts, {beside_colorless} with colorless mana available");
}

/// Auto-pass never skips a turn: every turn stops for the active player in their first main
/// phase, even when they have nothing to play.
#[test]
fn auto_pass_shows_every_turn() {
    let mut s = Session::new(pool());
    let (d0, d1) = (deck(&mut s, 5), deck(&mut s, 6));
    s.command(&format!("new 3\n{d0}\n---\n{d1}"));
    let num = |st: &str, key: &str| -> u32 {
        st.split(key).nth(1).and_then(|r| r.split([',', '}']).next()).and_then(|x| x.parse().ok()).unwrap_or(0)
    };
    let mut seen = std::collections::BTreeSet::new();
    let mut st = s.command("auto 1 1");
    for _ in 0..1500 {
        if st.contains("\"pending\":null") {
            break;
        }
        let (turn, active) = (num(&st, "\"turn\":"), num(&st, "\"active\":"));
        if st.contains("\"step\":\"PrecombatMain\"") && num(&st, "\"pending\":{\"decider\":") == active {
            seen.insert(turn);
        }
        // Only pass or confirm: the emptiest possible turns.
        let opts: Vec<&str> = st.split("{\"i\":").skip(1).collect();
        let pick = opts
            .iter()
            .find(|o| o.contains("\"cat\":\"pass\"") || o.contains("\"cat\":\"done\""))
            .or(opts.first())
            .map(|o| o.split(',').next().unwrap().to_string())
            .unwrap();
        s.command(&format!("respond {pick} -"));
        st = s.command("auto 1 1");
    }
    let last = num(&st, "\"turn\":");
    assert!(last > 5, "the game went on");
    for t in 1..last {
        assert!(seen.contains(&t), "turn {t} was skipped by auto-pass");
    }
}

/// Auto-pass stops don't depend on what a player holds: with an empty stack it stops only in the
/// active player's main phases (both of them, every turn), never at other steps because a card
/// with a free ability ({T}: …) is on the battlefield.
#[test]
fn auto_pass_stops_are_predictable() {
    let mut s = Session::new(pool());
    let mut max_work = 0;
    for seed in 1..4u64 {
        let (d0, d1) = (deck(&mut s, seed * 7), deck(&mut s, seed * 7 + 1));
        s.command(&format!("new {seed}\n{d0}\n---\n{d1}"));
        let num = |st: &str, key: &str| -> u32 {
            st.split(key).nth(1).and_then(|r| r.split([',', '}']).next()).and_then(|x| x.parse().ok()).unwrap_or(0)
        };
        let mut mains = std::collections::BTreeSet::new();
        let mut st = s.command("auto 1 1 -");
        // Progress: the same position (turn, step, stack) for 50 answers in a row is a cycle.
        let (mut at, mut same) = (String::new(), 0);
        // Like a player: a spell given up on (its payment cancelled: auto-pay leaves some routes,
        // through filter lands, to the player) isn't tried again that turn.
        let mut casting: Option<(u32, String)> = None;
        let mut gave_up: Vec<(u32, String)> = Vec::new();
        // Nor is an attack whose cost couldn't be paid (Norn's Annex).
        let mut no_attack: Option<u32> = None;
        for _ in 0..1500 {
            if st.contains("\"pending\":null") {
                break;
            }
            let step = st.split("\"step\":\"").nth(1).unwrap().split('"').next().unwrap().to_string();
            let (turn, active) = (num(&st, "\"turn\":"), num(&st, "\"active\":"));
            let pos = format!("{turn} {step} {}", st.matches("\"oid\"").count());
            same = if pos == at { same + 1 } else { 0 };
            at = pos;
            if same == 50 {
                // The game so far, to reproduce the cycle (`Session::load_replay`).
                let path = tcg_harness::repo_root().join("target/session-cycle.replay");
                std::fs::write(&path, s.replay_text()).unwrap();
                eprintln!("replay written to {}", path.display());
            }
            assert!(
                same < 50,
                "seed {seed}: no progress at {at}; pending: {}; pools: {:?}; objects: {:?}",
                st.split("\"pending\":").nth(1).map_or(String::new(), |x| x.chars().take(300).collect()),
                st.match_indices("\"pool\":")
                    .map(|(i, _)| st[i..].chars().take(40).collect::<String>())
                    .collect::<Vec<_>>(),
                st.split("{\"id\":")
                    .filter(|o| o.contains("\"zone\":\"battlefield\"") || o.contains("\"tapped\""))
                    .map(|o| o.chars().take(160).collect::<String>())
                    .collect::<Vec<_>>()
            );
            let decider = num(&st, "\"pending\":{\"decider\":");
            if st.contains("\"type\":\"priority\"") && st.contains("\"stack\":[]") {
                assert!(
                    (step == "PrecombatMain" || step == "PostcombatMain") && decider == active,
                    "seed {seed} turn {turn}: auto-pass stopped at {step} for player {decider}"
                );
                mains.insert((turn, step.clone()));
            }
            // Play lands and cast what can be cast; attack; otherwise pass or confirm.
            let opts: Vec<&str> = st.split("{\"i\":").skip(1).collect();
            let find =
                |p: &dyn Fn(&str) -> bool| opts.iter().find(|o| p(o)).map(|o| o.split(',').next().unwrap().to_string());
            let label =
                |o: &str| o.split("\"label\":\"").nth(1).and_then(|l| l.split('"').next()).unwrap_or("").to_string();
            let pick = find(&|o| {
                (o.contains("\"cat\":\"play\"") || o.contains("\"cat\":\"cast\""))
                    && !gave_up.contains(&(turn, label(o)))
            })
            .or_else(|| {
                find(&|o| {
                    (o.contains("\"cat\":\"attack\"") && no_attack != Some(turn)) || o.contains("\"cat\":\"pick\"")
                })
            })
            .or_else(|| find(&|o| o.contains("\"cat\":\"pass\"") || o.contains("\"cat\":\"done\"")))
            .unwrap_or_else(|| "0".into());
            let chosen = opts.iter().find(|o| o.split(',').next() == Some(pick.as_str())).copied().unwrap_or("");
            if chosen.contains("\"cat\":\"cast\"") {
                casting = Some((turn, label(chosen)));
            } else if chosen.contains("\"cat\":\"cancel\"") {
                if step == "DeclareAttackers" {
                    no_attack = Some(turn);
                }
                gave_up.extend(casting.take());
            } else if chosen.contains("\"cat\":\"pass\"") {
                casting = None;
            }
            // Every command answers fast: a slow one fails here, naming where (not a silent hang).
            // Measured in work (the engine's answers, those auto-pay gives its copies of the game
            // included), which no load changes: a limit of 1 s of wall clock failed under the
            // gate's parallel load. The time is kept only as a guard against a hang.
            let option: String = opts
                .iter()
                .find(|o| o.split(',').next() == Some(pick.as_str()))
                .map_or(String::new(), |o| o.chars().take(200).collect());
            let t = std::time::Instant::now();
            let work = tcg_kernel::stats::RESPOND.get();
            s.command(&format!("respond {pick} -"));
            st = s.command("auto 1 1 -");
            let (took, work) = (t.elapsed(), tcg_kernel::stats::RESPOND.get() - work);
            max_work = max_work.max(work);
            if work > ANSWER_WORK {
                // The game up to the slow answer, to reproduce it (`Session::load_replay`).
                let path = tcg_harness::repo_root().join("target/session-slow.replay");
                std::fs::write(&path, s.replay_text()).unwrap();
                eprintln!("replay written to {}", path.display());
            }
            assert!(
                work <= ANSWER_WORK && took < std::time::Duration::from_secs(10),
                "seed {seed} turn {turn}: answering {pick} took {work} answers of the engine ({took:?}); option: {option}; now: {}",
                st.split("\"pending\":").nth(1).map_or(String::new(), |x| x.chars().take(300).collect())
            );
        }
        let last = num(&st, "\"turn\":");
        for t in 1..last {
            for m in ["PrecombatMain", "PostcombatMain"] {
                assert!(mains.contains(&(t, m.to_string())), "seed {seed}: turn {t} had no stop in {m}");
            }
        }
    }
    println!("most work for one answer: {max_work} answers of the engine (limit {ANSWER_WORK})");
}

/// The most work one answer may take in `auto_pass_stops_are_predictable`, in the engine's answers
/// (`stats::RESPOND`), auto-pay's copies included: 71 at most on 2026-11-29 with the payment planned
/// once (a payment auto-pay couldn't finish cost thousands before), 497 once the view also marks
/// which offered spells are auto-castable (each started on a copy and planned); four times that is a
/// regression worth a look.
const ANSWER_WORK: u64 = 2000;

/// Rewinds are exact (P3, P4): undo returns to the state before the person's last answer, redo
/// comes back to the same state, a different answer makes a branch, and jumping to a node of
/// the old branch restores it, also across snapshots.
#[test]
fn rewinds_are_exact() {
    let mut s = Session::new(pool());
    let (d0, d1) = (deck(&mut s, 21), deck(&mut s, 22));
    s.command(&format!("new 9\n{d0}\n---\n{d1}"));
    let hash = |s: &mut Session| {
        let d = s.command("debug");
        d.split("\"hash\":").nth(1).unwrap().split(',').next().unwrap().to_string()
    };
    // Play a while: the person answers (index 0), auto-pass and auto-pay fill in.
    let mut history = Vec::new();
    for _ in 0..120 {
        let st = s.command("state");
        if st.contains("\"pending\":null") {
            break;
        }
        history.push(hash(&mut s));
        let r = s.command("respond 0 -");
        assert!(!r.contains("\"error\""), "{r}");
        s.command("auto 1 1 -");
    }
    let end = hash(&mut s);
    // Undo all the way back, checking each step against the recorded hashes.
    for h in history.iter().rev() {
        let r = s.command("undo");
        assert!(!r.contains("\"error\""), "{r}");
        assert_eq!(&hash(&mut s), h, "undo restores the state before the answer");
    }
    assert!(s.command("undo").contains("nothing to undo"));
    // Redo all the way forward.
    for _ in 0..history.len() {
        assert!(!s.command("redo").contains("\"error\""));
    }
    assert_eq!(hash(&mut s), end, "redo comes back to the same state");
    // Branch: go back 10 answers and answer differently where possible.
    for _ in 0..10 {
        s.command("undo");
    }
    let tree = s.command("tree");
    let before_branch = tree.matches("],[").count();
    let r = s.command("state");
    let n_opts = r.matches("{\"i\":").count();
    s.command(&format!("respond {} -", n_opts - 1));
    let tree2 = s.command("tree");
    assert!(tree2.matches("],[").count() >= before_branch, "the old branch is kept");
    // Jump to the last node of the old branch: the end state again.
    let last_old = tree
        .split("[[")
        .nth(1)
        .unwrap()
        .split("],[")
        .last()
        .unwrap()
        .split(',')
        .next()
        .unwrap()
        .parse::<usize>()
        .unwrap();
    let r = s.command(&format!("jump {last_old}"));
    assert!(!r.contains("\"error\""), "{r}");
    s.command("auto 1 1 -");
    // The person's last answer on the old branch, then what auto-pass did: the end state.
    assert_eq!(hash(&mut s), end, "the old branch is restored exactly");
}

/// Every deck preset in the page loads (each name is a playable card, 60 cards) and survives
/// random play.
#[test]
fn web_presets_load_and_play() {
    let src = std::fs::read_to_string(tcg_harness::repo_root().join("web/src/lib/presets.ts")).expect("presets");
    let start = src.find("export const PRESETS").expect("presets");
    let block = &src[start..start + src[start..].find("\n};").expect("end of presets")];
    let presets: Vec<(&str, String)> = block
        .lines()
        .filter_map(|l| {
            let name = l.trim().strip_prefix('\'')?.split('\'').next()?;
            let list = l.split('`').nth(1)?.replace("\\n", "\n");
            Some((name, list))
        })
        .collect();
    assert!(presets.len() >= 7, "{}", presets.len());
    let mut s = Session::new(pool());
    for (name, list) in &presets {
        // (A commander's line is one card.)
        let count: u32 = list.lines().map(|l| l.split(' ').next().unwrap().parse::<u32>().unwrap_or(1)).sum();
        assert_eq!(count, if list.contains("Commander:") { 100 } else { 60 }, "{name}");
        let r = s.command(&format!("new 7\n{list}\n---\n{list}"));
        assert!(!r.contains("\"error\""), "{name}: {r}");
        let r = s.command("agent 3000");
        assert!(!r.contains("\"error\""), "{name}: {r}");
    }
}

/// A transformed double-faced permanent shows its back face's image (712.6d: it has only the
/// back face's characteristics, its name among them).
#[test]
fn transformed_permanents_show_their_back_face() {
    let mut s = Session::new(pool());
    let r = s.command("new 5\n20 Gatstaf Shepherd\n40 Forest\n---\n60 Forest");
    assert!(!r.contains("\"error\""), "{r}");
    for _ in 0..400 {
        let st = s.command("agent 5");
        if let Some(at) = st.find("\"name\":\"Gatstaf Howler\"") {
            let obj = &st[st[..at].rfind('{').unwrap()..];
            let img = obj.split("\"img\":\"").nth(1).unwrap().split('"').next().unwrap();
            assert!(img.contains("/back/"), "{img}");
            let front = st.find("\"name\":\"Gatstaf Shepherd\"").map(|at| {
                let o = &st[st[..at].rfind('{').unwrap()..];
                o.split("\"img\":\"").nth(1).unwrap().split('"').next().unwrap().to_string()
            });
            if let Some(f) = front {
                assert!(f.contains("/front/"), "{f}");
            }
            return;
        }
        assert!(st.contains("\"pending\":{"), "the game ended before a transform");
    }
    panic!("no Gatstaf Shepherd transformed");
}

/// A token shows Scryfall's art for a token like it (cards/token-images.tsv); an ability on the
/// stack shows its source's.
#[test]
fn tokens_and_abilities_have_art() {
    let mut s = Session::new(pool());
    let r = s.command("new 7\n24 Prosperous Innkeeper\n36 Forest\n---\n60 Forest");
    assert!(!r.contains("\"error\""), "{r}");
    let img_of = |st: &str, at: usize| {
        let obj = &st[st[..at].rfind('{').unwrap()..];
        obj.split("\"img\":\"").nth(1).unwrap().split('"').next().unwrap().to_string()
    };
    let (mut token, mut ability) = (None, None);
    // The agent answers at random: it gets there, slowly.
    for _ in 0..5000 {
        let st = s.command("agent 1");
        if let Some(at) = st.find("\"name\":\"Treasure\"") {
            token.get_or_insert_with(|| img_of(&st, at));
        }
        if let Some(at) = st.find("\"name\":\"Prosperous Innkeeper (ability)\"") {
            ability.get_or_insert_with(|| img_of(&st, at));
        }
        if token.is_some() && ability.is_some() {
            break;
        }
        assert!(st.contains("\"pending\":{"), "the game ended first");
    }
    let treasure = std::fs::read_to_string(tcg_harness::repo_root().join("cards/token-images.tsv")).unwrap();
    let want = treasure
        .lines()
        .find_map(|l| l.strip_prefix("Treasure|artifact treasure|-|\t"))
        .expect("Treasure art in the table");
    assert_eq!(token.as_deref(), Some(want), "the Treasure token's art");
    let innkeeper = ability.expect("the Innkeeper's trigger on the stack");
    assert!(innkeeper.starts_with("https://"), "{innkeeper}");
}

/// A token with no abilities whose kind Scryfall also prints with abilities (a white 1/1 Soldier)
/// gets the art of a printing with no rules text (the table's "|vanilla" key), not a drawn face.
#[test]
fn a_vanilla_token_has_a_vanilla_printings_art() {
    let mut s = Session::new(pool());
    let r = s.command("new 3\n36 Raise the Alarm\n24 Plains\n---\n60 Plains");
    assert!(!r.contains("\"error\""), "{r}");
    let table = std::fs::read_to_string(tcg_harness::repo_root().join("cards/token-images.tsv")).unwrap();
    let want = table
        .lines()
        .find_map(|l| l.strip_prefix("Soldier|creature soldier|1/1|W|vanilla\t"))
        .expect("a vanilla white 1/1 Soldier in the table");
    for _ in 0..5000 {
        let st = s.command("agent 1");
        if let Some(at) = st.find("\"name\":\"Soldier\"") {
            let obj = &st[st[..at].rfind('{').unwrap()..];
            let img = obj.split("\"img\":\"").nth(1).unwrap().split('"').next().unwrap();
            assert_eq!(img, want, "the Soldier token's art");
            return;
        }
        assert!(st.contains("\"pending\":{"), "the game ended first");
    }
    panic!("no Soldier token was made");
}

/// The log reads as sentences (no raw event names), with kinds and rules; cards that can't be
/// played say why; a cost being paid says what's still owed.
#[test]
fn log_and_reasons_read_well() {
    let names: Vec<String> =
        tcg_harness::pool(&tcg_harness::repo_root()).into_iter().map(|c| c.name.to_string()).collect();
    let named: std::collections::HashSet<&str> = names.iter().flat_map(|n| n.split(' ')).collect();
    let mut s = Session::new(pool());
    // Random games: what the log shows is collected over a few of them (one may happen to have
    // no spell cast at all).
    let (mut saw_why, mut saw_owed, mut saw_head, mut saw_turn, mut saw_cast) = (false, false, false, false, false);
    for seed in [11u64, 21, 31, 41, 51] {
        let (d0, d1) = (deck(&mut s, seed), deck(&mut s, seed + 1));
        let started = s.command(&format!("new {seed}\n{d0}\n---\n{d1}"));
        assert!(!started.contains("\"error\""), "seed {seed}: {started}");
        for _ in 0..300 {
            let st = s.command("agent 3");
            assert!(st.contains("\"log\":["), "seed {seed}: not a state: {}", &st[..st.len().min(600)]);
            saw_why |= st.contains("\"why\":{\"");
            saw_owed |= !st.contains("\"owed\":\"\"");
            let log = &st[st.find("\"log\":[").unwrap()..st.find("],\"recent\"").unwrap()];
            saw_head |= log.contains("\"k\":\"head\"");
            saw_turn |= log.contains("\"k\":\"turn\"");
            saw_cast |= log.contains("\"r\":\"601.2i\"");
            // Every line reads as a sentence (step names aside).
            for line in log.split("{\"k\":").skip(1) {
                let t = line.split("\"t\":\"").nth(1).unwrap().split('"').next().unwrap();
                // CamelCase (an event's Rust name), not a word in capitals ("HYDRA" in a card name)
                // nor one of a card's name ("Ramirez DePietro").
                let camel = t.split(' ').any(|w| {
                    w.len() > 3
                        && !named.contains(w)
                        && w.chars().skip(1).any(|c| c.is_uppercase())
                        && w.chars().any(|c| c.is_lowercase())
                        && w.chars().all(char::is_alphabetic)
                });
                assert!(!camel || line.starts_with("\"step\""), "raw event name in {t:?}");
            }
            if !st.contains("\"pending\":{") {
                break;
            }
        }
        if saw_why && saw_owed && saw_head && saw_turn && saw_cast {
            break;
        }
    }
    assert!(saw_head && saw_turn && saw_cast, "head {saw_head}, turn {saw_turn}, cast {saw_cast}");
    assert!(saw_why, "no card ever said why it can't be played");
    assert!(saw_owed, "no cost was ever shown as owed");
}

/// Choices among cards the board doesn't show come with those cards (the page's picker), named:
/// Forbidden Alchemy's top four of the library.
#[test]
fn off_board_choices_carry_their_cards() {
    let mut s = Session::new(pool());
    s.command("new 4\n30 Forbidden Alchemy\n30 Island\n---\n60 Forest");
    let mut alchemy = None;
    for _ in 0..3000 {
        let st = s.command("state all");
        if !st.contains("\"pending\":{") {
            break;
        }
        if alchemy.is_none() && st.contains("\"kind\":\"Forbidden Alchemy: put into the hand") {
            alchemy = Some(st.clone());
        }
        let pick = st.find("\"label\":\"Cast Forbidden Alchemy\"").filter(|_| alchemy.is_none()).map(|at| {
            let i = st[..at].rfind("{\"i\":").unwrap() + 5;
            st[i..].split(',').next().unwrap().to_string()
        });
        match pick {
            Some(i) => s.command(&format!("respond {i} all")),
            None => s.command("agent 1"),
        };
        if alchemy.is_some() {
            break;
        }
    }
    let st = alchemy.expect("Forbidden Alchemy asked for its choice");
    let cards = &st[st.find("\"cards\":[").unwrap()..st.find("],\"from\"").unwrap()];
    assert_eq!(cards.matches("\"id\":").count(), 4, "{cards}");
    assert!(cards.contains("\"name\":\"Island\"") || cards.contains("\"name\":\"Forbidden Alchemy\""), "{cards}");
    assert!(!st.contains("\"label\":\"object "), "unnamed option in {st}");
}

/// A card the decider may play from another zone is named in its option (not "object …"), and
/// `pending.from` says where it is and what lets them, for the hand's ghosts (web: lib/ghosts): the
/// top card of a library with Courser of Kruphix out. Played, the log says where it came from.
/// CR: 401.5, 305.1
#[test]
fn cards_playable_from_another_zone_say_where_and_why() {
    let mut s = Session::new(pool());
    s.command("new 5\n30 Courser of Kruphix\n30 Forest\n---\n60 Forest");
    let mut seen = None;
    for _ in 0..3000 {
        let st = s.command("state");
        if !st.contains("\"pending\":{") {
            break;
        }
        // The top card, playable through Courser: its option and its `from` entry.
        if let Some(at) = st.find("\"from\":{\"")
            && st[at..].contains("[\"library\",[\"Courser of Kruphix\"],\"Forest\"]")
        {
            seen = Some(st.clone());
            break;
        }
        let cast = st.find("\"label\":\"Cast Courser of Kruphix\"").map(|at| {
            let i = st[..at].rfind("{\"i\":").unwrap() + 5;
            st[i..].split(',').next().unwrap().to_string()
        });
        match cast {
            Some(i) => s.command(&format!("respond {i} all")),
            None => s.command("agent 1"),
        };
    }
    let st = seen.expect("the top card was offered through Courser of Kruphix");
    assert!(!st.contains("\"label\":\"object ") && !st.contains("\"label\":\"Play \""), "unnamed option in {st}");
    // Play the top card: the log says it came from the top of the library.
    let from = &st[st.find("\"from\":{\"").unwrap() + 9..];
    let id = &from[..from.find('"').unwrap()];
    let at = st.find(&format!("\"cat\":\"play\",\"obj\":\"{id}\"")).expect("the top card's play option");
    let i = st[..at].rfind("{\"i\":").unwrap() + 5;
    let i = st[i..].split(',').next().unwrap().to_string();
    let after = s.command(&format!("respond {i} all"));
    assert!(after.contains("plays Forest from the top of their library"), "{after}");
}

/// Online play: a player's own view has neither another's decision nor their hand, and automation
/// limited to a seat answers nothing for another; answers applied one by one reach the same state.
#[test]
fn a_seat_sees_and_answers_only_its_own() {
    let mut s = Session::new(pool());
    let (d0, d1) = (deck(&mut s, 70), deck(&mut s, 71));
    let setup = format!("new 7\n{d0}\n---\n{d1}");
    s.command(&setup);
    let decider =
        |r: &str| r.split("\"decider\":").nth(1).and_then(|x| x.split(['}', ',']).next()?.parse::<i32>().ok());
    let mut waited = 0;
    for _ in 0..300 {
        let Some(d) = decider(&s.command("hash")).filter(|d| *d >= 0) else { break };
        let other = s.command(&format!("state seat{}", 1 - d));
        assert!(other.contains("\"type\":\"waiting\"") && other.contains("\"options\":[]"), "{other}");
        assert!(!s.command(&format!("state seat{d}")).contains("\"type\":\"waiting\""));
        let before = s.command("hash");
        s.command(&format!("auto 1 1 - {}", 1 - d));
        assert_eq!(s.command("hash"), before, "automation answered for another player");
        s.command("agent 1");
        waited += 1;
    }
    assert!(waited > 50);
    let end = s.command("hash");
    let answers = s.command("answers 0");
    let mut t = Session::new(pool());
    t.command(&setup);
    for a in answers.split('[').skip(2) {
        let r = t.command(&format!("answer {} 1", a.split(',').next().unwrap()));
        assert!(!r.contains("\"error\""), "{r}");
    }
    assert_eq!(t.command("hash"), end);
}

/// A deck list that names a commander makes a Commander game: 40 life, the commander in the command zone and
/// shown there, castable from it, and the tax afterwards; the same through a replay.
#[test]
fn a_commander_game() {
    let mut s = Session::new(pool());
    // As deck sites export it, the commander also listed with the rest.
    let list = |n: &str| format!("Commander\n1 {n}\n\nDeck\n1 {n}\n99 Plains\n");
    let d0 = list("Isamaru, Hound of Konda");
    let d1 = "Commander: Isamaru, Hound of Konda\n99 Plains".to_string();
    let r = s.command(&format!("new 3\n{d0}\n---\n{d1}"));
    assert!(r.contains("\"life\":40"), "{r}");
    assert_eq!(r.matches("\"commanders\":[[").count(), 2, "{r}");
    assert_eq!(r.matches("\"Isamaru, Hound of Konda\",0,[]").count(), 2, "{r}");
    let mut cast = false;
    for _ in 0..400 {
        let st = s.command("state");
        let option = |label: &str| {
            st.split("{\"i\":")
                .skip(1)
                .find(|o| o.contains(&format!("\"label\":\"{label}")))
                .and_then(|o| o.split(',').next().and_then(|n| n.parse::<u32>().ok()))
        };
        let i = option("Cast Isamaru").or_else(|| option("Play Plains")).unwrap_or(0);
        cast |= option("Cast Isamaru").is_some();
        // The first mana ability or payment, and auto-pay for the rest.
        s.command(&format!("respond {i}"));
        s.command("auto-pay");
        if s.command("state").contains("\"Isamaru, Hound of Konda\",2,[]") {
            break;
        }
    }
    assert!(cast, "offered from the command zone");
    assert!(s.command("state all").contains("\"Isamaru, Hound of Konda\",2,[]"), "cast once: a tax of {{2}}");
    let replay = s.replay_text();
    let mut s2 = Session::new(pool());
    s2.load_replay(&replay).expect("replays");
    assert_eq!(s2.state("all").unwrap(), s.state("all").unwrap());

    let e = s.command(&format!("new 3\n{d0}\n---\n60 Plains"));
    assert!(e.contains("Player 2's deck has no commander"), "{e}");
    let e = s.command(&format!("new 3\n{d0}\n---\nCommander: Isamaru, Hound of Konda\n60 Plains"));
    assert!(e.contains("903.5a"), "{e}");
    for seed in 0..20 {
        let r = s.command(&format!("random-deck {seed} commander"));
        let start = r.find("\"deck\":\"").expect("a deck") + 8;
        let d = r[start..r.len() - 2].replace("\\n", "\n").replace("\\\"", "\"");
        let r = s.command(&format!("new 1\n{d}\n---\n{d1}"));
        assert!(r.contains("\"life\":40"), "{d}\n{r}");
    }
}

/// The ways to cast a card are named for their alternative cost, at what they cost now: "Cast it
/// with dash for {2}{R}" (Goblin Heelcutter), not an unnamed "for … instead".
#[test]
fn casting_ways_are_named() {
    let mut s = Session::new(pool());
    let r = s.command("new 3\n24 Goblin Heelcutter\n36 Mountain\n---\n60 Forest");
    assert!(!r.contains("\"error\""), "{r}");
    for _ in 0..3000 {
        let st = s.command("agent 1");
        if st.contains("Cast it with dash for {2}{R}") {
            assert!(st.contains("Cast it for its mana cost"), "{st}");
            return;
        }
        assert!(!st.contains("instead\""), "an unnamed alternative cost: {st}");
        if !st.contains("\"pending\":{") {
            break;
        }
    }
    panic!("Goblin Heelcutter's ways were never asked");
}

/// A choice made where its subject is (arch: web.decisions): the mulligan is a yes or no about the hand
/// (`about`, no dialog); a discard of two from the hand and Brainstorm's two cards put back on top
/// (in order) are chosen in the hand (`select`), not in a dialog (`frame` null).
#[test]
fn choices_of_table_cards_are_made_on_the_table() {
    let field = |st: &str, key: &str| -> String {
        let at = st.find(&format!("\"{key}\":")).expect(key) + key.len() + 3;
        let rest = &st[at..];
        let end = if rest.starts_with('{') {
            let mut d = 0;
            rest.char_indices().find_map(|(i, c)| {
                match c {
                    '{' => d += 1,
                    '}' => d -= 1,
                    _ => {}
                }
                (d == 0).then_some(i + 1)
            })
        } else {
            rest.find([',', '}'])
        };
        rest[..end.unwrap_or(rest.len())].to_string()
    };
    let mut s = Session::new(pool());
    let r = s.command("new 11\n12 Brainstorm\n12 Careful Study\n36 Island\n---\n60 Forest");
    assert!(!r.contains("\"error\""), "{r}");
    let mut st = s.command("state seat0");
    for _ in 0..10 {
        if st.contains("Take a mulligan") && st.contains("\"decider\":0") {
            break;
        }
        s.command("agent 1");
        st = s.command("state seat0");
    }
    assert!(st.contains("Take a mulligan"), "{st}");
    assert_eq!(field(&st, "frame"), "null", "the mulligan isn't a dialog");
    assert_ne!(field(&st, "about"), "[]", "the hand it's about");
    let (mut discard, mut top) = (false, false);
    for _ in 0..4000 {
        let st = s.command("agent 1");
        if st.contains("\"select\":{") {
            let sel = field(&st, "select");
            assert_eq!(field(&st, "frame"), "null", "{sel}");
            if sel.contains("\"place\":\"top\"") && sel.contains("\"count\":2") {
                top = true;
            } else if sel.contains("\"place\":null") && sel.contains("\"count\":2") {
                assert!(sel.contains("\"prompt\":\"Discard 2"), "the discard says so: {sel}");
                discard = true;
            }
        }
        if discard && top {
            return;
        }
        if !st.contains("\"pending\":{") {
            break;
        }
    }
    panic!("not seen: discard {discard}, Brainstorm's top {top}");
}

/// A card keeps its own image when another card has a face of that name (Careful Study, and
/// Spellbook Seeker's Adventure "Careful Study"); an Adventure's name isn't a back face.
#[test]
fn a_card_named_like_another_cards_face_has_its_own_image() {
    let images = std::fs::read_to_string(tcg_harness::repo_root().join("cards/images.tsv")).expect("images");
    let own = images
        .lines()
        .find(|l| l.split('\t').nth(1) == Some("Careful Study"))
        .and_then(|l| l.split('\t').nth(2))
        .expect("Careful Study's image")
        .to_string();
    let mut s = Session::new(pool());
    let r = s.command("new 2\n60 Careful Study\n---\n60 Forest");
    assert!(!r.contains("\"error\""), "{r}");
    let mut st = s.command("state seat0");
    for _ in 0..10 {
        if st.contains("\"name\":\"Careful Study\"") {
            break;
        }
        s.command("agent 1");
        st = s.command("state seat0");
    }
    assert!(st.contains(&format!("\"img\":\"{own}\"")), "Careful Study shows {own}");
    assert!(!st.contains("/back/"), "no back face for a card without one");
}

/// Auto-pass stops for the player's own triggered ability when they could respond: Urza's Saga's
/// chapter III goes on the stack without their choosing, and until it leaves the Saga stays (704.5s)
/// and its first two abilities can be activated. (It doesn't stop over a spell they cast or an ability
/// they activated: they hold priority over those only by choice, 117.3c.)
/// CR: 704.5s, 117.3c
#[test]
fn auto_pass_stops_for_your_own_trigger_you_could_respond_to() {
    let mut s = Session::new(pool());
    let r = s.command("new 3\n40 Urza's Saga\n20 Ornithopter\n---\n60 Forest");
    assert!(!r.contains("\"error\""), "{r}");
    let mut st = s.command("auto 1 1 -");
    for _ in 0..400 {
        if st.contains("\"pending\":null") {
            break;
        }
        // Player 0 deciding with chapter III on the stack (not merely on the Saga's card): auto-pass
        // stopped there.
        let stack = st.split("\"stack\":[").nth(1).and_then(|x| x.split("],\"exile\"").next()).unwrap_or("");
        if st.contains("\"pending\":{\"decider\":0")
            && st.contains("\"type\":\"priority\"")
            && stack.contains("Search your library for an artifact card")
        {
            return;
        }
        let opts: Vec<&str> = st.split("{\"i\":").skip(1).collect();
        let pick =
            |p: &dyn Fn(&str) -> bool| opts.iter().find(|o| p(o)).map(|o| o.split(',').next().unwrap().to_string());
        // Play a land when it can; otherwise pass or confirm; else the first option.
        let i = pick(&|o| o.contains("\"cat\":\"play\""))
            .or_else(|| pick(&|o| o.contains("\"cat\":\"pass\"") || o.contains("\"cat\":\"done\"")))
            .unwrap_or_else(|| "0".into());
        s.command(&format!("respond {i} -"));
        st = s.command("auto 1 1 -");
    }
    panic!("auto-pass never stopped with Urza's Saga's chapter III on the stack");
}

/// Auto-pay pays a cost's forced choice: "{T}, Sacrifice this artifact" doesn't ask which artifact
/// (the only candidate is the source). Paying the cost is one step of activating it (601.2h).
/// CR: 601.2h
#[test]
fn auto_pay_sacrifices_the_source_without_asking() {
    let mut s = Session::new(pool());
    let r = s.command("new 4\n60 Mishra's Bauble\n---\n60 Forest");
    assert!(!r.contains("\"error\""), "{r}");
    let opts = |st: &str| -> Vec<String> { st.split("{\"i\":").skip(1).map(str::to_string).collect() };
    let index = |o: &str| o.split(',').next().unwrap().to_string();
    let mut st = s.command("auto 1 1 -");
    // Who starts, mulligans: the first option (or keeping), until a Bauble can be cast.
    let mut cast = None;
    for _ in 0..20 {
        cast = opts(&st).into_iter().find(|o| o.contains("\"cat\":\"cast\"") && o.contains("Mishra"));
        if cast.is_some() {
            break;
        }
        let o = opts(&st);
        let keep = o.iter().find(|o| o.contains("\"label\":\"Keep")).or(o.first()).expect("an option");
        s.command(&format!("respond {} -", index(keep)));
        st = s.command("auto 1 1 -");
    }
    // Player 0 casts a Bauble, then activates it once it is on the battlefield.
    let cast = cast.unwrap_or_else(|| panic!("cast a Bauble: {st}"));
    s.command(&format!("respond {} -", index(&cast)));
    st = s.command("auto 1 1 -");
    let graveyard =
        |st: &str| st.split("\"graveyard\":[").nth(1).and_then(|g| g.split(']').next()).unwrap_or("").to_string();
    let activate = opts(&st)
        .into_iter()
        .find(|o| o.contains("Mishra") && !o.contains("\"cat\":\"cast\"") && !o.contains("\"cat\":\"pass\""))
        .unwrap_or_else(|| panic!("activate the Bauble: {st}"));
    s.command(&format!("respond {} -", index(&activate)));
    // Its target: a player.
    st = s.command("state");
    let target = opts(&st).into_iter().next().expect("a target");
    s.command(&format!("respond {} -", index(&target)));
    st = s.command("auto 1 1 -");
    assert!(
        graveyard(&st).contains("Mishra's Bauble"),
        "the Bauble was sacrificed without a question; pending: {}",
        st.split("\"pending\":").nth(1).map_or(String::new(), |x| x.chars().take(300).collect())
    );
}

/// A choice named in words (`choose-number :options`) is offered in those words, not as numbers:
/// Black Dragon Gate asks for "White", "Blue", "Red" or "Green" as it enters.
#[test]
fn a_choice_in_words_shows_its_words() {
    let mut s = Session::new(pool());
    let r = s.command("new 5\n60 Black Dragon Gate\n---\n60 Forest");
    assert!(!r.contains("\"error\""), "{r}");
    let opts = |st: &str| -> Vec<String> { st.split("{\"i\":").skip(1).map(str::to_string).collect() };
    let index = |o: &str| o.split(',').next().unwrap().to_string();
    let mut st = s.command("auto 1 1 -");
    for _ in 0..30 {
        if st.contains("\"label\":\"White\"") {
            for c in ["White", "Blue", "Red", "Green"] {
                assert!(st.contains(&format!("\"label\":\"{c}\"")), "{c} offered: {st}");
            }
            assert!(!st.contains("\"label\":\"0\""), "no bare numbers");
            return;
        }
        // Who starts, mulligans, then play the Gate.
        let o = opts(&st);
        let pick = o
            .iter()
            .find(|o| o.contains("\"cat\":\"play\""))
            .or_else(|| o.iter().find(|o| o.contains("\"label\":\"Keep")))
            .or(o.first())
            .expect("an option");
        s.command(&format!("respond {} -", index(pick)));
        st = s.command("auto 1 1 -");
    }
    panic!("the Gate's color was never asked: {st}");
}

/// With every step a stop (the page's default since 2026-11-29: `PRIORITY_STEPS`), a player who can
/// act gets priority in each step, on the opponent's turn too: a Lightning Bolt in hand with a
/// Mountain untapped stops auto-pass in the opponent's upkeep, draw step, beginning and end of combat
/// and end step. (The page sent no stops by default, and auto-pass went through all of them: no
/// combat tricks.) Without a spell to cast, those steps are passed (nothing to do there).
/// CR: 117.3a, 117.3b, 503.1, 507.1, 511.1, 513.1
#[test]
fn auto_pass_stops_where_the_player_can_act() {
    let mut s = Session::new(pool());
    let deck = "30 Mountain\n30 Lightning Bolt";
    let stops = "Upkeep,Draw,BeginningOfCombat,DeclareAttackers,DeclareBlockers,CombatDamage,EndOfCombat,End";
    let mut st = s.command(&format!("new 4\n{deck}\n---\n{deck}"));
    let field = |st: &str, key: &str| -> String {
        st.split(key).nth(1).and_then(|r| r.split([',', '}']).next()).unwrap_or("").trim_matches('"').to_string()
    };
    // (step, whether the decider is the active player) where a Bolt could be cast.
    let mut stopped = std::collections::BTreeSet::new();
    for _ in 0..600 {
        if st.contains("\"pending\":null") {
            break;
        }
        let opts: Vec<&str> = st.split("{\"i\":").skip(1).collect();
        let decider = field(&st, "\"pending\":{\"decider\":");
        if st.contains("\"kind\":\"Priority\"") && opts.iter().any(|o| o.contains("Cast Lightning Bolt")) {
            stopped.insert((field(&st, "\"step\":"), decider == field(&st, "\"active\":")));
        }
        // Play a land when it can, never a Bolt: pass, confirm, keep.
        let pick = opts
            .iter()
            .find(|o| o.contains("\"cat\":\"play\""))
            .or_else(|| opts.iter().find(|o| o.contains("\"cat\":\"pass\"") || o.contains("\"cat\":\"done\"")))
            .or(opts.first())
            .map(|o| o.split(',').next().unwrap().to_string())
            .unwrap();
        s.command(&format!("respond {pick} -"));
        st = s.command(&format!("auto 1 1 {stops}"));
        if field(&st, "\"turn\":").parse::<u32>().unwrap_or(0) > 6 {
            break;
        }
    }
    for step in ["Upkeep", "Draw", "BeginningOfCombat", "DeclareAttackers", "EndOfCombat", "End"] {
        assert!(stopped.contains(&(step.to_string(), false)), "the opponent's {step}: {stopped:?}");
    }
}

/// The cards a question is about are listed once each: a delayed ability that triggers once for one
/// of simultaneous events (603.7b) names each event's object, or its source when the event has none
/// (a player losing life), so two such events named the source twice, and the page, which lists the
/// cards by id, crashed (`each_key_duplicate` in ChoiceDialog, in production, 2026-11-29).
/// CR: 603.7b
#[test]
fn a_question_names_each_card_once() {
    let extra = r#"
%%CARD
(card "Test Omen" (cost {0}) (types instant)
  (spell (delayed (loses-life q (players)) :once (gain-life q 1))))
%%CARD
(card "Test Drain" (cost {0}) (types instant)
  (spell (together (for-each p (players) (lose-life p 1)))))
"#;
    let bundle = tcg_play::bundle(&tcg_harness::repo_root());
    // The test cards go with the other cards, before the raw files.
    let at = bundle.find("%%RAW\n").expect("raw section");
    let bundle = format!("{}{}{}", &bundle[..at], extra.trim_start(), &bundle[at..]);
    let mut s = Session::new(Pool::from_bundle(&bundle).expect("pool"));
    let deck = "30 Test Omen\n30 Test Drain";
    let mut st = s.command(&format!("new 3\n{deck}\n---\n{deck}"));
    let mut cast = Vec::new();
    for _ in 0..80 {
        if let Some(frame) = st
            .split("\"frame\":")
            .nth(1)
            .filter(|f| f.split("\"cards\"").next().is_some_and(|h| h.contains("\"kind\":\"options\"")))
        {
            let cards = frame.split("\"cards\":[").nth(1).and_then(|c| c.split("]}").next()).unwrap_or("");
            let ids: Vec<&str> = cards.split("{\"id\":").skip(1).map(|c| c.split(',').next().unwrap_or("")).collect();
            if frame.contains("Test Omen") {
                let mut unique = ids.clone();
                unique.sort();
                unique.dedup();
                assert_eq!(unique.len(), ids.len(), "each card once: {ids:?}");
                return;
            }
        }
        let opts: Vec<&str> = st.split("{\"i\":").skip(1).collect();
        let pick =
            |what: &str| opts.iter().find(|o| o.contains(what)).map(|o| o.split(',').next().unwrap().to_string());
        let stack_empty = st.contains("\"stack\":[]");
        // Omen first, then Drain once the Omen has resolved (its delayed ability exists); otherwise the
        // first option (keep, pass, the first event).
        let next = if !cast.contains(&"omen") && pick("Cast Test Omen").is_some() {
            cast.push("omen");
            pick("Cast Test Omen")
        } else if cast == ["omen"] && stack_empty && pick("Cast Test Drain").is_some() {
            cast.push("drain");
            pick("Cast Test Drain")
        } else {
            pick("\"cat\":\"pass\"").or_else(|| Some("0".into()))
        };
        s.command(&format!("respond {} -", next.unwrap()));
        st = s.command("auto 1 1 -");
    }
    panic!("the Omen's choice of event never came: {st}");
}
