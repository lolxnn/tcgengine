//! `tcg pool | run | bench`

use std::process::ExitCode;
use std::time::Instant;

use tcg_base::Pcg64;
use tcg_harness::{db, play_out, random_setup};
use tcg_kernel::{Audience, CardId, Event, Game, Limits, Outcome};

const USAGE: &str = "\
usage:
  tcg pool                         the K1 card pool from cards/raw, with capability status
  tcg run [--seed N] [--log]       play one random game; --log prints the omniscient event log
  tcg bench [--games N]            random games per second and decisions per second";

fn flag(args: &[String], name: &str) -> Option<u64> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).and_then(|v| v.parse().ok())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("pool") => {
            let db = db();
            for i in 0..db.len() {
                let c = db.get(CardId(i)).expect("card");
                let status = match db.support(CardId(i)) {
                    Some(Ok(())) => "playable".to_string(),
                    Some(Err(why)) => format!("gated: {why}"),
                    None => "?".into(),
                };
                println!("{:<20} {:<40} {status}", c.name, c.oracle_id.as_deref().unwrap_or("-"));
            }
        }
        Some("run") => {
            let seed = flag(&args, "--seed").unwrap_or(1);
            let db = db();
            let mut g = Game::new(db.clone(), random_setup(&db, seed, Limits::default())).expect("setup");
            let decisions = play_out(&mut g, &mut Pcg64::new(u128::from(seed), 1));
            if args.iter().any(|a| a == "--log") {
                for e in g.events(Audience::Omniscient) {
                    println!("{e:?}");
                }
            }
            let outcome = match g.outcome() {
                Some(Outcome::Win(p)) => format!("player {} wins", p.0),
                Some(Outcome::Draw) => "draw".into(),
                Some(Outcome::LimitDraw { limit, turn }) => format!("draw: limit {limit:?} at turn {turn}"),
                None => "unfinished".into(),
            };
            let losses: Vec<String> = g
                .events(Audience::Omniscient)
                .into_iter()
                .filter_map(|e| match e {
                    Event::LoseGame { player, reason } => Some(format!("player {} lost ({reason:?})", player.0)),
                    _ => None,
                })
                .collect();
            println!(
                "seed {seed}: {outcome} after {} turns, {decisions} decisions; {}",
                g.turn_number(),
                losses.join(", ")
            );
            println!("state hash {}", g.state_hash());
        }
        Some("bench") => {
            let games = flag(&args, "--games").unwrap_or(200);
            let db = db();
            let start = Instant::now();
            let (mut decisions, mut turns) = (0u64, 0u64);
            for seed in 0..games {
                let mut g = Game::new(db.clone(), random_setup(&db, seed, Limits::default())).expect("setup");
                decisions += play_out(&mut g, &mut Pcg64::new(u128::from(seed), 1));
                turns += u64::from(g.turn_number());
            }
            let secs = start.elapsed().as_secs_f64();
            println!(
                "{games} games in {secs:.2}s: {:.0} games/s, {:.0} decisions/s, {:.1} turns/game, {:.0} decisions/game",
                games as f64 / secs,
                decisions as f64 / secs,
                turns as f64 / games as f64,
                decisions as f64 / games as f64
            );
        }
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::FAILURE;
        }
    }
    ExitCode::SUCCESS
}
