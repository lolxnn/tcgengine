//! Replay files: the deck lists, the seed and every answer; loading one reproduces the game exactly.

use super::*;

impl Session {
    pub fn replay_text(&self) -> String {
        // Answers made automatically are marked `*` (undo skips them after loading).
        let answers: Vec<String> = self.path[1..]
            .iter()
            .map(|&n| format!("{}{}", if self.nodes[n].human { "" } else { "*" }, self.nodes[n].answer))
            .collect();
        format!(
            "tcg-replay 1\nseed {}\ndeck0\n{}\ndeck1\n{}\nanswers {}\n",
            self.seed,
            self.decks[0].trim(),
            self.decks[1].trim(),
            answers.join(" ")
        )
    }

    /// Rebuild a game from a replay file (the answers are applied in order).
    pub fn load_replay(&mut self, text: &str) -> Result<(), String> {
        let text = text.trim_start();
        let rest = text.strip_prefix("tcg-replay 1\n").ok_or("not a tcg replay")?;
        let (seed_line, rest) = rest.split_once('\n').ok_or("seed")?;
        let seed: u64 = seed_line.trim().strip_prefix("seed ").and_then(|s| s.parse().ok()).ok_or("seed")?;
        let rest = rest.strip_prefix("deck0\n").ok_or("deck0")?;
        let (d0, rest) = rest.split_once("\ndeck1\n").ok_or("deck1")?;
        let (d1, answers) = rest.split_once("\nanswers").ok_or("answers")?;
        self.start(seed, d0, d1)?;
        for a in answers.split_whitespace() {
            self.human = !a.starts_with('*');
            let i: u32 = a.trim_start_matches('*').parse().map_err(|_| "answer")?;
            self.respond(i)?;
        }
        self.human = false;
        Ok(())
    }
}
