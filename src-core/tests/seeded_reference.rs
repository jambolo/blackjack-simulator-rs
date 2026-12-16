//! Seeded runs must reproduce the statistics recorded from the original TypeScript simulator
//! (same mulberry32 seed, same rules, same shoe count), value for value.

use blackjack_simulator_rs_core::rng::create_seeded_rng;
use blackjack_simulator_rs_core::simulator::{BlackjackGame, play_shoes};
use blackjack_simulator_rs_core::types::BlackjackRules;
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
struct Case {
    seed: u32,
    shoes: u64,
    rules: BlackjackRules,
    stats: Value,
}

#[test]
fn seeded_runs_match_the_reference_statistics() {
    let cases: Vec<Case> =
        serde_json::from_str(include_str!("fixtures/seeded-reference.json")).unwrap();
    assert_eq!(cases.len(), 8);
    for case in cases {
        let mut game = BlackjackGame::with_rng(case.rules, create_seeded_rng(case.seed)).unwrap();
        play_shoes(&mut game, case.shoes, |_, _| {});
        let stats = serde_json::to_value(game.stats()).unwrap();
        assert_eq!(
            stats, case.stats,
            "seed {} with {:?}",
            case.seed, case.rules
        );
    }
}
