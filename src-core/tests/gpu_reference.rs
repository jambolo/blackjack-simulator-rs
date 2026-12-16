//! The GPU must give exactly the statistics the CPU engine gives for the same cards. The shoe,
//! its random numbers and the count are redone here in plain Rust; play and settlement come from
//! `BlackjackGame`. Every adapter of the machine is tested, software renderers included; without
//! any adapter the tests pass without checking anything.

use std::sync::atomic::AtomicBool;

use blackjack_simulator_rs_core::betting::calculate_bet_size;
use blackjack_simulator_rs_core::error::SimulationError;
use blackjack_simulator_rs_core::gpu_simulator::GpuSimulator;
use blackjack_simulator_rs_core::multi_threaded_simulator::run_simulation_multi_threaded;
use blackjack_simulator_rs_core::simulator::{BlackjackGame, finalize_stats};
use blackjack_simulator_rs_core::types::{
    BlackjackRules, Card, DECK_COUNTS, DEFAULT_RULES, Outcome, PEEK_STYLES, PartialStats, Rank,
    SimulationStats, Suit, TrueCountStats, valid_penetrations,
};

const SEED: u64 = 0x0123_4567_89ab_cdef;

// Card values in the order the shader scans them.
const VALUES: [Rank; 10] = [
    Rank::Two,
    Rank::Three,
    Rank::Four,
    Rank::Five,
    Rank::Six,
    Rank::Seven,
    Rank::Eight,
    Rank::Nine,
    Rank::Ace,
    Rank::Ten,
];
// Hi-Lo tag of each value.
const TAGS: [i32; 10] = [1, 1, 1, 1, 1, 0, 0, 0, -1, -1];

fn philox4x32_10(mut counter: [u32; 4], mut key: [u32; 2]) -> [u32; 4] {
    for _ in 0..10 {
        let product0 = 0xd251_1f53 * u64::from(counter[0]);
        let product1 = 0xcd9e_8d57 * u64::from(counter[2]);
        counter = [
            (product1 >> 32) as u32 ^ counter[1] ^ key[0],
            product1 as u32,
            (product0 >> 32) as u32 ^ counter[3] ^ key[1],
            product0 as u32,
        ];
        key = [
            key[0].wrapping_add(0x9e37_79b9),
            key[1].wrapping_add(0xbb67_ae85),
        ];
    }
    counter
}

#[derive(Clone)]
struct Xoshiro128PlusPlus([u32; 4]);

impl Xoshiro128PlusPlus {
    fn next(&mut self) -> u32 {
        let s = &mut self.0;
        let result = s[0].wrapping_add(s[3]).rotate_left(7).wrapping_add(s[0]);
        let shifted = s[1] << 9;
        s[2] ^= s[0];
        s[3] ^= s[1];
        s[1] ^= s[2];
        s[0] ^= s[3];
        s[2] ^= shifted;
        s[3] = s[3].rotate_left(11);
        result
    }
}

#[derive(Clone)]
struct Shoe {
    rng: Xoshiro128PlusPlus,
    full: [u32; 10],
    undealt: [u32; 10],
    in_play: [u32; 10],
    running_count: i32,
    reshuffles: u32,
}

impl Shoe {
    fn new(deck_count: u32, seed: u64, shoe: u64) -> Self {
        let mut full = [4 * deck_count; 10];
        full[9] = 16 * deck_count;
        let counter = [shoe as u32, (shoe >> 32) as u32, 0, 0];
        let key = [seed as u32, (seed >> 32) as u32];
        Shoe {
            rng: Xoshiro128PlusPlus(philox4x32_10(counter, key)),
            full,
            undealt: full,
            in_play: [0; 10],
            running_count: 0,
            reshuffles: 0,
        }
    }

    fn undealt_count(&self) -> u32 {
        self.undealt.iter().sum()
    }

    fn true_count(&self) -> i32 {
        (self.running_count * 52).div_euclid(self.undealt_count().max(26) as i32)
    }

    fn draw(&mut self) -> Card {
        if self.undealt_count() == 0 {
            self.running_count = 0;
            for (value, tag) in TAGS.iter().enumerate() {
                self.undealt[value] = self.full[value] - self.in_play[value];
                self.running_count += tag * self.in_play[value] as i32;
            }
            self.reshuffles += 1;
        }
        let random = u64::from(self.rng.next());
        let mut index = ((random * u64::from(self.undealt_count())) >> 32) as u32;
        let mut value = 0;
        while index >= self.undealt[value] {
            index -= self.undealt[value];
            value += 1;
        }
        self.undealt[value] -= 1;
        self.in_play[value] += 1;
        self.running_count += TAGS[value];
        Card::new(Suit::Spades, VALUES[value])
    }
}

// Plays shoes 0..shoes with the CPU engine. Also returns the number of mid-round reshuffles.
fn reference(rules: &BlackjackRules, shoes: u64) -> (SimulationStats, u32) {
    // More cards than any round takes, padded to two decks. With two decks left at reshuffle the
    // engine then starts over after every round; the real shoe is tracked here.
    const ROUND_CARDS: usize = 40;
    let padding = [Card::new(Suit::Spades, Rank::Two); 104 - ROUND_CARDS];
    let cut = (rules.penetration * 52.0).floor() as u32;

    let mut game = BlackjackGame::new(BlackjackRules {
        penetration: 2.0,
        ..*rules
    })
    .unwrap();
    let mut stats = PartialStats::default();
    let mut reshuffles = 0;
    for index in 0..shoes {
        let mut shoe = Shoe::new(rules.deck_count, SEED, index);
        while shoe.undealt_count() >= cut {
            let true_count = shoe.true_count();
            shoe.in_play = [0; 10];
            let mut ahead = shoe.clone();
            let mut script: Vec<Card> = (0..ROUND_CARDS).map(|_| ahead.draw()).collect();
            script.extend_from_slice(&padding);
            game.deck_mut().load_cards(&script);
            let round = game.play_hand();

            let hands = &round.player_hands;
            let dealt = round.dealer_hand.cards.len()
                + hands.iter().map(|hand| hand.cards.len()).sum::<usize>();
            assert!(dealt <= ROUND_CARDS);
            for _ in 0..dealt {
                shoe.draw();
            }

            let count = |outcome| round.results.iter().filter(|&&o| o == outcome).count() as u64;
            let blackjacks = count(Outcome::Blackjack);
            let wins = count(Outcome::Win) + blackjacks;
            let losses = count(Outcome::Loss);
            let pushes = count(Outcome::Push);
            stats.total_hands += 1;
            stats.wins += wins;
            stats.losses += losses;
            stats.pushes += pushes;
            stats.blackjacks += blackjacks;
            stats.surrenders += hands.iter().filter(|hand| hand.surrendered).count() as u64;
            stats.doubles += hands.iter().filter(|hand| hand.doubled).count() as u64;
            stats.splits += hands.len() as u64 - 1;
            stats.net_winnings += round.net_win;
            stats.sum_squared_net_win += round.net_win * round.net_win;
            *stats.true_count_frequency.entry(true_count).or_default() += 1;
            let bin: &mut TrueCountStats = stats.true_count_stats.entry(true_count).or_default();
            bin.hands += 1;
            bin.wins += wins;
            bin.losses += losses;
            bin.pushes += pushes;
            bin.blackjacks += blackjacks;
            bin.net_winnings += round.net_win;
            bin.total_returns += round.net_win * calculate_bet_size(true_count);
        }
        stats.total_shoes += 1;
        reshuffles += shoe.reshuffles;
    }
    (finalize_stats(&stats), reshuffles)
}

// Every rule combination the UI offers.
fn all_rules() -> Vec<BlackjackRules> {
    let mut all = Vec::new();
    for deck_count in DECK_COUNTS {
        for &penetration in valid_penetrations(deck_count) {
            for peek_style in PEEK_STYLES {
                for flags in 0..32 {
                    all.push(BlackjackRules {
                        peek_style,
                        deck_count,
                        penetration,
                        dealer_hits_soft17: flags & 1 != 0,
                        double_after_split: flags & 2 != 0,
                        resplit_aces: flags & 4 != 0,
                        hit_after_split_aces: flags & 8 != 0,
                        late_surrender: flags & 16 != 0,
                    });
                }
            }
        }
    }
    all
}

fn simulators() -> Vec<GpuSimulator> {
    let simulators: Vec<GpuSimulator> = GpuSimulator::all()
        .into_iter()
        .map(|simulator| simulator.unwrap_or_else(|error| panic!("{error}")))
        .collect();
    for simulator in &simulators {
        println!("{} ({})", simulator.name(), simulator.api());
    }
    simulators
}

fn run(simulator: &GpuSimulator, rules: &BlackjackRules, shoes: f64, seed: u64) -> SimulationStats {
    let abort = AtomicBool::new(false);
    simulator
        .run_simulation(rules, shoes, seed, |_, _| {}, &abort)
        .unwrap_or_else(|error| panic!("{} ({}): {error}", simulator.name(), simulator.api()))
}

#[test]
fn the_reference_generator_matches_the_philox_test_vectors() {
    assert_eq!(
        philox4x32_10([0; 4], [0; 2]),
        [0x6627_e8d5, 0xe169_c58d, 0xbc57_ac4c, 0x9b00_dbd8]
    );
    assert_eq!(
        philox4x32_10([u32::MAX; 4], [u32::MAX; 2]),
        [0x408f_276d, 0x41c8_3b0e, 0xa20b_c7c6, 0x6d54_51fd]
    );
}

#[test]
fn matches_the_cpu_engine_under_every_rule_combination() {
    let simulators = simulators();
    if simulators.is_empty() {
        return;
    }
    for rules in all_rules() {
        let shoes = match rules.deck_count {
            1 => 300,
            2 => 100,
            _ => 20,
        };
        let (expected, _) = reference(&rules, shoes);
        for simulator in &simulators {
            let actual = run(simulator, &rules, shoes as f64, SEED);
            let name = (simulator.name(), simulator.api());
            assert_eq!(actual, expected, "{name:?} with {rules:?}");
        }
    }
}

#[test]
fn matches_the_cpu_engine_when_the_shoe_runs_out_during_a_round() {
    let simulators = simulators();
    for deck_count in [1, 2] {
        // Deeper than the UI allows, where running out is practically unreachable
        let rules = BlackjackRules {
            deck_count,
            penetration: 0.1,
            ..DEFAULT_RULES
        };
        let (expected, reshuffles) = reference(&rules, 1000);
        assert!(reshuffles > 100, "{reshuffles}");
        for simulator in &simulators {
            let actual = run(simulator, &rules, 1000.0, SEED);
            assert_eq!(actual, expected, "{}", simulator.name());
        }
    }
}

#[test]
fn agrees_with_the_cpu_threads_statistically() {
    let abort = AtomicBool::new(false);
    for simulator in simulators() {
        for deck_count in DECK_COUNTS {
            let rules = BlackjackRules {
                deck_count,
                penetration: valid_penetrations(deck_count)[0],
                late_surrender: true,
                ..DEFAULT_RULES
            };
            let shoes = 120_000.0 / f64::from(deck_count);
            let gpu = run(&simulator, &rules, shoes, SEED);
            let cpu = run_simulation_multi_threaded(&rules, shoes, |_, _| {}, &abort).unwrap();
            let error = gpu
                .house_edge_standard_error
                .hypot(cpu.house_edge_standard_error);
            let difference = (gpu.house_edge - cpu.house_edge).abs();
            assert!(difference < 5.0 * error, "{difference} with {rules:?}");
            let deviation = gpu.standard_deviation / cpu.standard_deviation;
            assert!((deviation - 1.0).abs() < 0.02, "{deviation} with {rules:?}");
        }
    }
}

#[test]
fn plays_exactly_the_requested_shoes_and_reports_progress() {
    let abort = AtomicBool::new(false);
    for simulator in simulators() {
        for shoes in [1.0, 64.0, 65.0, 20_001.0] {
            let mut reports = Vec::new();
            let stats = simulator
                .run_simulation(
                    &DEFAULT_RULES,
                    shoes,
                    SEED,
                    |progress, stats| reports.push((progress, stats.clone())),
                    &abort,
                )
                .unwrap();
            assert_eq!(stats.total_shoes as f64, shoes);
            assert_eq!(
                stats.true_count_frequency.values().sum::<u64>(),
                stats.total_hands
            );
            assert!(reports.is_sorted_by(|a, b| a.0 < b.0));
            assert_eq!(reports.last().unwrap(), &(100.0, stats));
        }
    }
}

#[test]
fn the_seed_determines_the_result() {
    for simulator in simulators() {
        // Batch sizes depend on timing, so equal results also show that batching does not matter
        let first = run(&simulator, &DEFAULT_RULES, 30_000.0, SEED);
        assert_eq!(run(&simulator, &DEFAULT_RULES, 30_000.0, SEED), first);
        assert_ne!(run(&simulator, &DEFAULT_RULES, 30_000.0, SEED + 1), first);
        assert_ne!(
            run(&simulator, &DEFAULT_RULES, 30_000.0, SEED ^ (1 << 40)),
            first
        );
    }
}

#[test]
fn rejects_bad_input_and_stops_when_aborted() {
    for simulator in simulators() {
        let run = |rules: &BlackjackRules, shoes, aborted| {
            let abort = AtomicBool::new(aborted);
            simulator.run_simulation(rules, shoes, SEED, |_, _| {}, &abort)
        };
        assert_eq!(
            run(&DEFAULT_RULES, 0.5, false),
            Err(SimulationError::InvalidTargetShoes(0.5))
        );
        assert_eq!(
            run(&DEFAULT_RULES, 1.0, true),
            Err(SimulationError::Aborted)
        );
        for (deck_count, penetration) in [(0, 1.0), (3, 1.0), (8, 1.0), (6, 0.0), (6, f64::NAN)] {
            let unsupported = BlackjackRules {
                deck_count,
                penetration,
                ..DEFAULT_RULES
            };
            let result = run(&unsupported, 1.0, false);
            assert!(
                matches!(result, Err(SimulationError::Failed(_))),
                "{unsupported:?}"
            );
        }

        let abort = AtomicBool::new(false);
        let mut calls = 0;
        let result = simulator.run_simulation(
            &DEFAULT_RULES,
            1e9,
            SEED,
            |_, _| {
                calls += 1;
                abort.store(true, std::sync::atomic::Ordering::Relaxed);
            },
            &abort,
        );
        assert_eq!(result, Err(SimulationError::Aborted));
        assert_eq!(calls, 1);
    }
}
