//! Plays a seeded run and prints the raw statistics as JSON, for comparing against another
//! implementation. Usage: seeded <seed> <shoes> [rules JSON]

use blackjack_simulator_rs_core::rng::create_seeded_rng;
use blackjack_simulator_rs_core::simulator::{BlackjackGame, play_shoes};
use blackjack_simulator_rs_core::types::{BlackjackRules, DEFAULT_RULES};

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let seed: u32 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(1);
    let shoes: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(100);
    let rules: BlackjackRules = match args.get(3) {
        Some(json) => serde_json::from_str(json).map_err(|error| error.to_string())?,
        None => DEFAULT_RULES,
    };
    let mut game = BlackjackGame::with_rng(rules, create_seeded_rng(seed))?;
    play_shoes(&mut game, shoes, |_, _| {});
    println!(
        "{}",
        serde_json::to_string(&game.stats()).map_err(|error| error.to_string())?
    );
    Ok(())
}
