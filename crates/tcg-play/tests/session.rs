//! The simulator session: games start from deck lists, every legal response has a label, and
//! a replay file reproduces the game exactly.

use tcg_play::{Pool, Session};

fn pool() -> Pool {
    Pool::from_bundle(&tcg_play::bundle(&tcg_harness::repo_root())).expect("pool")
}

fn deck(s: &mut Session, seed: u64) -> String {
    let r = s.command(&format!("random-deck {seed}"));
    let start = r.find("\"deck\":\"").unwrap() + 8;
    r[start..r.len() - 2].replace("\\n", "\n")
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
