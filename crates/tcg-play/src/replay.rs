//! Replay files: the deck lists, the seed and every answer; loading one reproduces the game exactly.
//!
//! `tcg-replay 1` is a two-player game (`deck0`, `deck1`); `tcg-replay 2` any number of seats
//! (`deck0` … `deckN`, in seat order). A two-player game is still written as version 1, so a
//! reader of version 1 keeps reading every two-player game.

use super::*;

impl Session {
    pub fn replay_text(&self) -> String {
        // Answers made automatically are marked `*` (undo skips them after loading).
        let answers: Vec<String> = self.path[1..]
            .iter()
            .map(|&n| format!("{}{}", if self.nodes[n].human { "" } else { "*" }, self.nodes[n].answer))
            .collect();
        let version = if self.decks.len() == 2 { 1 } else { 2 };
        let decks: String = self.decks.iter().enumerate().map(|(i, d)| format!("deck{i}\n{}\n", d.trim())).collect();
        format!("tcg-replay {version}\nseed {}\n{decks}answers {}\n", self.seed, answers.join(" "))
    }

    /// Rebuild a game from a replay file (the answers are applied in order).
    pub fn load_replay(&mut self, text: &str) -> Result<(), String> {
        let text = text.trim_start();
        let rest = text
            .strip_prefix("tcg-replay 1\n")
            .or_else(|| text.strip_prefix("tcg-replay 2\n"))
            .ok_or("not a tcg replay")?;
        let (seed_line, rest) = rest.split_once('\n').ok_or("seed")?;
        let seed: u64 = seed_line.trim().strip_prefix("seed ").and_then(|s| s.parse().ok()).ok_or("seed")?;
        let (decks, answers) = rest.split_once("\nanswers").ok_or("answers")?;
        // `deck0\n…\ndeck1\n…`: each marker on a line of its own, in seat order.
        let mut lists: Vec<&str> = Vec::new();
        let mut rest = decks.strip_prefix("deck0\n").ok_or("deck0")?;
        for i in 1.. {
            match rest.split_once(&format!("\ndeck{i}\n")) {
                Some((d, more)) => {
                    lists.push(d);
                    rest = more;
                }
                None => {
                    lists.push(rest);
                    break;
                }
            }
        }
        self.start(seed, &lists)?;
        for a in answers.split_whitespace() {
            self.human = !a.starts_with('*');
            let i: u32 = a.trim_start_matches('*').parse().map_err(|_| "answer")?;
            self.respond(i)?;
        }
        self.human = false;
        Ok(())
    }
}
