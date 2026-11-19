//! A debugging tool, not a check: loads `target/session-cycle.replay` (written by the session
//! test when a game stops making progress) and plays the answers in `TCG_INSPECT` (default:
//! the cycle's own, "0 1 0 0 0"; `auto` runs auto-pay and auto-pass as the session test does),
//! printing each decision and its options.
//!   TCG_INSPECT="0 1 0" cargo test --release -p tcg-play --test inspect -- --ignored --nocapture

use tcg_play::{Pool, Session};

#[test]
#[ignore]
fn inspect_saved_replay() {
    let root = tcg_harness::repo_root();
    let mut s = Session::new(Pool::from_bundle(&tcg_play::bundle(&root)).unwrap());
    let text = std::fs::read_to_string(root.join("target/session-cycle.replay")).unwrap();
    s.load_replay(&text).unwrap();
    let show = |what: &str, st: &str| {
        let p = st.split("\"pending\":").nth(1).unwrap_or("");
        let kind: String = p.split("\"kind\":").nth(1).unwrap_or("").split("\",").next().unwrap_or("").into();
        let decider: String = p.split("\"decider\":").nth(1).unwrap_or("").chars().take(1).collect();
        let opts: Vec<String> =
            p.split("\"label\":\"").skip(1).map(|o| o.split('"').next().unwrap().to_string()).take(16).collect();
        eprintln!("{what}: player {decider}, {kind}\n    {opts:?}");
    };
    show("loaded", &s.command("state -"));
    let answers = std::env::var("TCG_INSPECT").unwrap_or_else(|_| "0 1 0 0 0".into());
    for a in answers.split_whitespace() {
        let cmd = if a == "auto" { "auto 1 1 -".to_string() } else { format!("respond {a} -") };
        show(&format!("after {a}"), &s.command(&cmd));
    }
}
