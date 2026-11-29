//! A profiling driver for the simulator session (ignored: not a test). It plays the owner's Commander
//! presets (web/src/lib/presets.ts: Henzie against Inspirit) from a fixed seed, both seats answering as
//! the page's scripted player does (a land, the first spell auto-pay can pay in a main phase, else pass;
//! a payment auto-pay left is cancelled), each answer followed by the page's `auto` command, and prints
//! the time per command. Only the session's commands are used, so the same file runs against older code.
//!   cargo test --release -p tcg-play --test profile_session -- --ignored --nocapture
//!   samply record --save-only -o P.json.gz -- target/release/deps/profile_session-* --ignored --nocapture

use tcg_play::{Pool, Session};

fn preset(name: &str) -> String {
    let text = std::fs::read_to_string(tcg_harness::repo_root().join("web/src/lib/presets.ts")).expect("presets");
    let start = text.find(&format!("'{name}': `")).expect("preset") + name.len() + 5;
    let end = start + text[start..].find('`').expect("end of preset");
    text[start..end].replace("\\n", "\n")
}

#[test]
#[ignore]
fn profile_session() {
    let games: u64 = std::env::var("PROFILE_GAMES").ok().and_then(|x| x.parse().ok()).unwrap_or(4);
    let stops = "PrecombatMain,PostcombatMain,Upkeep,Draw,BeginningOfCombat,DeclareAttackers,DeclareBlockers,CombatDamage,EndOfCombat,End";
    let mut s = Session::new(Pool::from_bundle(&tcg_play::bundle(&tcg_harness::repo_root())).expect("pool"));
    let (d0, d1) = (preset("Commander: Henzie"), preset("Commander: Inspirit"));
    let mut times: Vec<f64> = Vec::new();
    let mut marks: Vec<f64> = Vec::new();
    // Marks whose plan ran out of its budget (shown as unknown).
    let mut unknown = 0usize;
    for seed in 0..games {
        let mut st = s.command(&format!("new {}\n{d0}\n---\n{d1}", 9 + seed));
        let mut failed: Vec<String> = Vec::new();
        let mut last = String::new();
        for _ in 0..3000 {
            let turn: u32 = st
                .split("\"turn\":")
                .nth(1)
                .and_then(|r| r.split(',').next())
                .and_then(|x| x.parse().ok())
                .unwrap_or(0);
            if st.contains("\"pending\":null") || turn > 12 {
                break;
            }
            let step = st.split("\"step\":\"").nth(1).and_then(|r| r.split('"').next()).unwrap_or("").to_string();
            let kind = st.split("\"type\":\"").nth(1).and_then(|r| r.split('"').next()).unwrap_or("").to_string();
            let opts: Vec<&str> = st.split("{\"i\":").skip(1).collect();
            let idx = |o: &&str| o.split(',').next().unwrap().to_string();
            let find = |pred: &dyn Fn(&str) -> bool| opts.iter().find(|o| pred(o)).map(idx);
            let pick = if (kind == "mana" || kind == "pay") && opts.iter().any(|o| o.contains("\"cat\":\"cancel\"")) {
                failed.push(format!("{turn}|{step}|{last}"));
                find(&|o| o.contains("\"cat\":\"cancel\""))
            } else {
                find(&|o| o.contains("Keep this hand"))
                    .or_else(|| find(&|o| o.contains("\"cat\":\"play\"")))
                    .or_else(|| {
                        if !step.contains("Main") {
                            return None;
                        }
                        let o = opts.iter().find(|o| {
                            o.contains("\"cat\":\"cast\"")
                                && !o.contains("\"auto\":false")
                                && !failed.iter().any(|f| {
                                    f == &format!("{turn}|{step}|{}", o.split("\"obj\":").nth(1).unwrap_or(""))
                                })
                        })?;
                        last = o.split("\"obj\":").nth(1).unwrap_or("").to_string();
                        Some(idx(o))
                    })
                    .or_else(|| find(&|o| o.contains("\"cat\":\"pass\"") || o.contains("\"cat\":\"done\"")))
                    .or_else(|| find(&|o| !o.contains("\"cat\":\"cancel\"")))
            };
            let Some(pick) = pick else { break };
            let t = std::time::Instant::now();
            s.command(&format!("respond {pick} -"));
            st = s.command(&format!("auto 1 1 {stops}"));
            times.push(t.elapsed().as_secs_f64() * 1000.0);
            // The page asks for the marks once the answer is drawn, one option per task (since
            // 2026-11-29): each timed apart.
            let marked: Vec<String> = st
                .split("{\"i\":")
                .skip(1)
                .filter(|o| o.contains("\"cat\":\"cast\"") || o.contains("\"cat\":\"activate\""))
                .map(|o| o.split(',').next().unwrap().to_string())
                .collect();
            for i in marked {
                let t = std::time::Instant::now();
                let m = s.command(&format!("marks {i}"));
                if m.contains("\"error\"") {
                    break;
                }
                marks.push(t.elapsed().as_secs_f64() * 1000.0);
                unknown += usize::from(m.contains(",null]"));
            }
        }
    }
    if !marks.is_empty() {
        marks.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let sum: f64 = marks.iter().sum();
        println!(
            "marks {} ({unknown} unknown) total {:.0} ms mean {:.2} p95 {:.2} max {:.1}",
            marks.len(),
            sum,
            sum / marks.len() as f64,
            marks[(marks.len() * 95 / 100).min(marks.len() - 1)],
            marks[marks.len() - 1]
        );
    }
    times.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let sum: f64 = times.iter().sum();
    let q = |f: f64| times[((times.len() as f64 * f) as usize).min(times.len() - 1)];
    println!(
        "answers {} total {:.0} ms mean {:.2} p50 {:.2} p95 {:.2} max {:.1}",
        times.len(),
        sum,
        sum / times.len() as f64,
        q(0.5),
        q(0.95),
        q(1.0)
    );
}
