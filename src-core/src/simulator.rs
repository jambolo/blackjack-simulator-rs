//! `BlackjackGame` plays one round at a time; `run_simulation` is the single-threaded runner.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::betting::calculate_bet_size;
use crate::blackjack_engine::{Deck, calculate_hand, deal_counted, is_blackjack};
use crate::card_counter::HiLoCounter;
use crate::dealer_logic::DealerLogic;
use crate::error::SimulationError;
use crate::player_logic::PlayerLogic;
use crate::rng::Rng;
use crate::types::{
    BlackjackRules, Card, Cards, GameResult, Hand, Outcome, PartialStats, PeekStyle,
    SimulationStats, TrueCountStats,
};

/// Derives win rate, house edge, standard deviation and per-bin values from raw counters.
pub fn finalize_stats(raw: &PartialStats) -> SimulationStats {
    let n = raw.total_hands as f64;
    let decisions = raw.wins + raw.losses;
    let win_rate = if decisions > 0 {
        raw.wins as f64 / decisions as f64 * 100.0
    } else {
        0.0
    };
    let house_edge = if raw.total_hands > 0 {
        -(raw.net_winnings / n) * 100.0
    } else {
        0.0
    };
    let standard_deviation = if raw.total_hands > 0 {
        (raw.sum_squared_net_win / n - (raw.net_winnings / n).powi(2))
            .max(0.0)
            .sqrt()
    } else {
        0.0
    };
    let house_edge_standard_error = if raw.total_hands > 0 {
        standard_deviation / n.sqrt() * 100.0
    } else {
        0.0
    };

    let true_count_stats = raw
        .true_count_stats
        .iter()
        .map(|(&true_count, bin)| {
            let bin_decisions = bin.wins + bin.losses;
            let finalized = TrueCountStats {
                win_rate: if bin_decisions > 0 {
                    bin.wins as f64 / bin_decisions as f64 * 100.0
                } else {
                    0.0
                },
                bet_amount: calculate_bet_size(true_count),
                ..*bin
            };
            (true_count, finalized)
        })
        .collect();

    SimulationStats {
        total_hands: raw.total_hands,
        total_shoes: raw.total_shoes,
        wins: raw.wins,
        losses: raw.losses,
        pushes: raw.pushes,
        blackjacks: raw.blackjacks,
        surrenders: raw.surrenders,
        doubles: raw.doubles,
        splits: raw.splits,
        net_winnings: raw.net_winnings,
        sum_squared_net_win: raw.sum_squared_net_win,
        true_count_frequency: raw.true_count_frequency.clone(),
        true_count_stats,
        win_rate,
        house_edge,
        standard_deviation,
        house_edge_standard_error,
    }
}

// Per-true-count counters, stored densely so the per-round path does no map lookups.
#[derive(Clone, Copy, Default)]
struct Bin {
    frequency: u64,
    hands: u64,
    wins: u64,
    losses: u64,
    pushes: u64,
    blackjacks: u64,
    net_winnings: f64,
    total_returns: f64,
}

#[derive(Clone, Default)]
struct Totals {
    total_hands: u64,
    total_shoes: u64,
    wins: u64,
    losses: u64,
    pushes: u64,
    blackjacks: u64,
    net_winnings: f64,
    sum_squared_net_win: f64,
}

fn new_hand(cards: &[Card], bet: f64) -> Hand {
    let (total, soft) = calculate_hand(cards);
    Hand {
        cards: Cards::from_slice(cards),
        total,
        soft,
        is_blackjack: is_blackjack(cards),
        doubled: false,
        surrendered: false,
        from_split: false,
        split_aces: false,
        bet,
    }
}

pub struct BlackjackGame {
    deck: Deck,
    rules: BlackjackRules,
    totals: Totals,
    bins: Vec<Bin>,
    // The true count of bins[0] is -bin_offset.
    bin_offset: i32,
    player_logic: PlayerLogic,
    dealer_logic: DealerLogic,
    card_counter: HiLoCounter,
    current_hand_true_count: i32,
    result: GameResult,
}

impl BlackjackGame {
    /// A game on a freshly shuffled shoe. Fails if no single strategy chart matches the rules.
    pub fn new(rules: BlackjackRules) -> Result<Self, String> {
        Self::with_deck(rules, Deck::new(rules.deck_count))
    }

    /// A game whose shoe is shuffled with the given random source.
    pub fn with_rng(rules: BlackjackRules, rng: Rng) -> Result<Self, String> {
        Self::with_deck(rules, Deck::with_rng(rules.deck_count, rng))
    }

    /// A game on an injected shoe.
    pub fn with_deck(rules: BlackjackRules, deck: Deck) -> Result<Self, String> {
        // |running count| <= 20 per deck and decks remaining >= 0.5, so |true count| <= 40 per deck.
        let bin_offset = 40 * rules.deck_count.max(1) as i32;
        let dealer_logic = DealerLogic::new(rules);
        Ok(BlackjackGame {
            deck,
            rules,
            totals: Totals::default(),
            bins: vec![Bin::default(); 2 * bin_offset as usize + 1],
            bin_offset,
            player_logic: PlayerLogic::new(rules)?,
            result: GameResult {
                player_hands: Vec::with_capacity(4),
                dealer_hand: dealer_logic.create_hand(&[]),
                results: Vec::with_capacity(4),
                net_win: 0.0,
            },
            dealer_logic,
            card_counter: HiLoCounter::new(rules.deck_count),
            current_hand_true_count: 0,
        })
    }

    /// Direct access to the shoe, for scripting rounds with `Deck::load_cards`.
    pub fn deck_mut(&mut self) -> &mut Deck {
        &mut self.deck
    }

    pub fn card_counter(&self) -> &HiLoCounter {
        &self.card_counter
    }

    // Settles every player hand against the dealer hand.
    fn calculate_results(&mut self) {
        let dealer = self.result.dealer_hand;
        let mut net_win = 0.0;
        self.result.results.clear();

        for hand in &self.result.player_hands {
            let (outcome, win_amount) = if hand.surrendered {
                // A dealer blackjack (possible only with no hole card) voids the surrender
                (
                    Outcome::Loss,
                    if dealer.is_blackjack {
                        -hand.bet
                    } else {
                        -hand.bet * 0.5
                    },
                )
            } else if hand.total > 21 {
                (Outcome::Loss, -hand.bet)
            } else if dealer.total > 21 {
                if hand.is_blackjack {
                    (Outcome::Blackjack, hand.bet * 1.5) // 3:2 payout
                } else {
                    (Outcome::Win, hand.bet)
                }
            } else if hand.is_blackjack && !dealer.is_blackjack {
                (Outcome::Blackjack, hand.bet * 1.5) // 3:2 payout
            } else if dealer.is_blackjack && !hand.is_blackjack {
                (Outcome::Loss, -hand.bet)
            } else if hand.total > dealer.total {
                (Outcome::Win, hand.bet)
            } else if hand.total < dealer.total {
                (Outcome::Loss, -hand.bet)
            } else {
                (Outcome::Push, 0.0)
            };
            self.result.results.push(outcome);
            net_win += win_amount;
        }

        self.result.net_win = net_win;
    }

    #[inline]
    fn bin_index(&self, true_count: i32) -> usize {
        (true_count + self.bin_offset) as usize
    }

    /// Plays one round with a 1-unit initial bet.
    pub fn play_hand(&mut self) -> &GameResult {
        if self.deck.needs_new_shoe(self.rules.penetration) {
            self.deck.reset(self.rules.deck_count);
            self.card_counter.reset(self.rules.deck_count);
        }
        self.deck.start_round();

        let true_count_at_start = self.card_counter.true_count_integer();
        self.current_hand_true_count = true_count_at_start;
        let index = self.bin_index(true_count_at_start);
        self.bins[index].frequency += 1;

        match self.rules.peek_style {
            PeekStyle::European => self.play_european_round(),
            PeekStyle::American => self.play_american_round(),
        }
        self.calculate_results();
        self.update_stats();
        self.finish_shoe_if_needed();
        &self.result
    }

    #[inline]
    fn deal_card(&mut self) -> Card {
        deal_counted(&mut self.deck, &mut self.card_counter)
    }

    fn play_player_hands(&mut self, dealer_up_card: u32) {
        self.player_logic.play_player_hands(
            &mut self.result.player_hands,
            dealer_up_card,
            &mut self.deck,
            &mut self.card_counter,
        );
    }

    fn play_dealer_hand(&mut self) {
        self.dealer_logic.play_dealer_hand(
            &mut self.result.dealer_hand,
            &mut self.deck,
            &mut self.card_counter,
        );
    }

    // Dealer takes a hole card and peeks for blackjack before the player acts.
    fn play_american_round(&mut self) {
        let player_card1 = self.deal_card();
        let dealer_card1 = self.deal_card();
        let player_card2 = self.deal_card();
        let dealer_card2 = self.deal_card();

        self.result.player_hands.clear();
        self.result
            .player_hands
            .push(new_hand(&[player_card1, player_card2], 1.0));
        self.result.dealer_hand = self.dealer_logic.create_hand(&[dealer_card1, dealer_card2]);

        if self.dealer_logic.has_blackjack(&self.result.dealer_hand) {
            return;
        }

        let dealer_up_card = self.dealer_logic.up_card_value(&self.result.dealer_hand);
        self.play_player_hands(dealer_up_card);

        if self
            .result
            .player_hands
            .iter()
            .any(|h| h.total <= 21 && !h.surrendered && !h.is_blackjack)
        {
            self.play_dealer_hand();
        }
    }

    // No hole card: dealer draws a second card only after the player acts, and a dealer
    // blackjack then takes every bet still in play, including doubles, splits and surrenders.
    fn play_european_round(&mut self) {
        let player_card1 = self.deal_card();
        let dealer_card1 = self.deal_card();
        let player_card2 = self.deal_card();

        self.result.player_hands.clear();
        self.result
            .player_hands
            .push(new_hand(&[player_card1, player_card2], 1.0));
        self.result.dealer_hand = self.dealer_logic.create_hand(&[dealer_card1]);

        let dealer_up_card = self.dealer_logic.up_card_value(&self.result.dealer_hand);
        self.play_player_hands(dealer_up_card);

        if self.result.player_hands.iter().any(|h| h.total <= 21) {
            let card = self.deal_card();
            let dealer = &mut self.result.dealer_hand;
            dealer.cards.push(card);
            let (total, soft) = calculate_hand(&dealer.cards);
            dealer.total = total;
            dealer.soft = soft;
            dealer.is_blackjack = is_blackjack(&dealer.cards);
            if !dealer.is_blackjack
                && self
                    .result
                    .player_hands
                    .iter()
                    .any(|h| h.total <= 21 && !h.surrendered && !h.is_blackjack)
            {
                self.play_dealer_hand();
            }
        }
    }

    fn finish_shoe_if_needed(&mut self) {
        if self.deck.needs_new_shoe(self.rules.penetration) {
            self.totals.total_shoes += 1;
            self.deck.reset(self.rules.deck_count);
            self.card_counter.reset(self.rules.deck_count);
        }
    }

    fn update_stats(&mut self) {
        let net_win = self.result.net_win;
        self.totals.total_hands += 1;
        self.totals.net_winnings += net_win;
        self.totals.sum_squared_net_win += net_win * net_win;

        let true_count = self.current_hand_true_count;
        let index = self.bin_index(true_count);
        let bin = &mut self.bins[index];
        bin.hands += 1;
        bin.net_winnings += net_win;
        // Returns scale the 1-unit result by the bet for this true count
        bin.total_returns += net_win * calculate_bet_size(true_count);

        for outcome in &self.result.results {
            match outcome {
                Outcome::Win => {
                    self.totals.wins += 1;
                    bin.wins += 1;
                }
                Outcome::Loss => {
                    self.totals.losses += 1;
                    bin.losses += 1;
                }
                Outcome::Push => {
                    self.totals.pushes += 1;
                    bin.pushes += 1;
                }
                Outcome::Blackjack => {
                    // Blackjack counts as a win
                    self.totals.blackjacks += 1;
                    self.totals.wins += 1;
                    bin.blackjacks += 1;
                    bin.wins += 1;
                }
            }
        }
    }

    /// The raw counters so far.
    pub fn partial_stats(&self) -> PartialStats {
        let counts = self.player_logic.counts();
        let mut true_count_frequency = BTreeMap::new();
        let mut true_count_stats = BTreeMap::new();
        for (index, bin) in self.bins.iter().enumerate() {
            if bin.frequency == 0 && bin.hands == 0 {
                continue;
            }
            let true_count = index as i32 - self.bin_offset;
            true_count_frequency.insert(true_count, bin.frequency);
            true_count_stats.insert(
                true_count,
                TrueCountStats {
                    hands: bin.hands,
                    wins: bin.wins,
                    losses: bin.losses,
                    pushes: bin.pushes,
                    blackjacks: bin.blackjacks,
                    net_winnings: bin.net_winnings,
                    win_rate: 0.0,
                    bet_amount: calculate_bet_size(true_count),
                    total_returns: bin.total_returns,
                },
            );
        }
        PartialStats {
            total_hands: self.totals.total_hands,
            total_shoes: self.totals.total_shoes,
            wins: self.totals.wins,
            losses: self.totals.losses,
            pushes: self.totals.pushes,
            blackjacks: self.totals.blackjacks,
            surrenders: counts.surrenders,
            doubles: counts.doubles,
            splits: counts.splits,
            net_winnings: self.totals.net_winnings,
            sum_squared_net_win: self.totals.sum_squared_net_win,
            true_count_frequency,
            true_count_stats,
        }
    }

    /// The statistics so far, with derived values. Builds maps; not for the per-round path.
    pub fn stats(&self) -> SimulationStats {
        finalize_stats(&self.partial_stats())
    }

    #[inline]
    pub fn completed_shoes(&self) -> u64 {
        self.totals.total_shoes
    }
}

/// Plays rounds until `target_shoes` shoes are complete, calling `on_shoe_complete` after each.
pub fn play_shoes(
    game: &mut BlackjackGame,
    target_shoes: u64,
    mut on_shoe_complete: impl FnMut(&BlackjackGame, u64),
) {
    while game.completed_shoes() < target_shoes {
        let before = game.completed_shoes();
        game.play_hand();
        if game.completed_shoes() != before {
            on_shoe_complete(game, game.completed_shoes());
        }
    }
}

/// Single-threaded runner, in batches of 200 shoes. Checks `abort` between batches.
pub fn run_simulation(
    rules: &BlackjackRules,
    target_shoes: u64,
    mut on_progress: impl FnMut(f64, &SimulationStats),
    abort: &AtomicBool,
) -> Result<SimulationStats, SimulationError> {
    const BATCH: u64 = 200;
    if abort.load(Ordering::Relaxed) {
        return Err(SimulationError::Aborted);
    }

    let mut game = BlackjackGame::new(*rules).map_err(SimulationError::Failed)?;
    let mut done = 0;
    while done < target_shoes {
        if abort.load(Ordering::Relaxed) {
            return Err(SimulationError::Aborted);
        }
        play_shoes(&mut game, (done + BATCH).min(target_shoes), |_, _| {});
        done = game.completed_shoes();
        on_progress(
            (done as f64 / target_shoes as f64 * 100.0).min(99.0),
            &game.stats(),
        );
    }

    let final_stats = game.stats();
    on_progress(100.0, &final_stats);
    Ok(final_stats)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::create_seeded_rng;
    use crate::types::DEFAULT_RULES;
    use crate::types::test_support::{card, cards, labels};

    fn hand(total: u32) -> Hand {
        Hand {
            cards: Cards::new(),
            total,
            soft: false,
            is_blackjack: false,
            doubled: false,
            surrendered: false,
            from_split: false,
            split_aces: false,
            bet: 1.0,
        }
    }

    fn natural() -> Hand {
        Hand {
            is_blackjack: true,
            ..hand(21)
        }
    }

    // Settles one player hand against a dealer hand.
    fn settle(player: Hand, dealer: Hand) -> GameResult {
        let mut game = BlackjackGame::new(DEFAULT_RULES).unwrap();
        game.result.player_hands = vec![player];
        game.result.dealer_hand = dealer;
        game.calculate_results();
        game.result
    }

    // Plays one round from a shoe that deals `script` and then twos.
    fn play_script(rules: BlackjackRules, script: &[&str], filler: usize) -> GameResult {
        let mut shoe = cards(script);
        shoe.extend(std::iter::repeat_n(card("2"), filler));
        let mut deck = Deck::new(6);
        deck.load_cards(&shoe);
        BlackjackGame::with_deck(rules, deck)
            .unwrap()
            .play_hand()
            .clone()
    }

    fn play_american(script: &[&str]) -> GameResult {
        play_script(DEFAULT_RULES, script, 110)
    }

    fn play_european(script: &[&str]) -> GameResult {
        play_script(
            BlackjackRules {
                peek_style: PeekStyle::European,
                ..DEFAULT_RULES
            },
            script,
            110,
        )
    }

    fn play_european_ls(script: &[&str]) -> GameResult {
        let rules = BlackjackRules {
            peek_style: PeekStyle::European,
            late_surrender: true,
            ..DEFAULT_RULES
        };
        play_script(rules, script, 110)
    }

    fn assert_close(actual: f64, expected: f64, tolerance: f64) {
        assert!(
            (actual - expected).abs() < tolerance,
            "{actual} is not within {tolerance} of {expected}"
        );
    }

    #[test]
    fn settles_a_surrender_as_a_half_bet_loss() {
        let r = settle(
            Hand {
                surrendered: true,
                ..hand(12)
            },
            hand(20),
        );
        assert_eq!(r.results, [Outcome::Loss]);
        assert_eq!(r.net_win, -0.5);
    }

    #[test]
    fn player_bust_loses_even_when_dealer_busts() {
        let r = settle(hand(23), hand(24));
        assert_eq!(r.results, [Outcome::Loss]);
        assert_eq!(r.net_win, -1.0);
    }

    #[test]
    fn wins_when_dealer_busts() {
        let r = settle(hand(18), hand(22));
        assert_eq!(r.results, [Outcome::Win]);
        assert_eq!(r.net_win, 1.0);
    }

    #[test]
    fn pays_blackjack_when_dealer_busts() {
        let r = settle(natural(), hand(22));
        assert_eq!(r.results, [Outcome::Blackjack]);
        assert_eq!(r.net_win, 1.5);
    }

    #[test]
    fn pays_blackjack_against_dealer_non_blackjack_21() {
        let r = settle(natural(), hand(21));
        assert_eq!(r.results, [Outcome::Blackjack]);
        assert_eq!(r.net_win, 1.5);
    }

    #[test]
    fn dealer_blackjack_beats_a_multi_card_player_21() {
        let r = settle(hand(21), natural());
        assert_eq!(r.results, [Outcome::Loss]);
        assert_eq!(r.net_win, -1.0);
    }

    #[test]
    fn wins_with_a_higher_total() {
        let r = settle(hand(20), hand(19));
        assert_eq!(r.results, [Outcome::Win]);
        assert_eq!(r.net_win, 1.0);
    }

    #[test]
    fn loses_with_a_lower_total() {
        let r = settle(hand(17), hand(18));
        assert_eq!(r.results, [Outcome::Loss]);
        assert_eq!(r.net_win, -1.0);
    }

    #[test]
    fn pushes_on_equal_totals() {
        let r = settle(hand(19), hand(19));
        assert_eq!(r.results, [Outcome::Push]);
        assert_eq!(r.net_win, 0.0);
    }

    #[test]
    fn pushes_when_both_have_blackjack() {
        let r = settle(natural(), natural());
        assert_eq!(r.results, [Outcome::Push]);
        assert_eq!(r.net_win, 0.0);
    }

    #[test]
    fn settles_a_doubled_win_at_twice_the_bet() {
        let r = settle(
            Hand {
                bet: 2.0,
                doubled: true,
                ..hand(20)
            },
            hand(18),
        );
        assert_eq!(r.results, [Outcome::Win]);
        assert_eq!(r.net_win, 2.0);
    }

    #[test]
    fn settles_a_doubled_loss_at_twice_the_bet() {
        let r = settle(
            Hand {
                bet: 2.0,
                doubled: true,
                ..hand(15)
            },
            hand(19),
        );
        assert_eq!(r.results, [Outcome::Loss]);
        assert_eq!(r.net_win, -2.0);
    }

    #[test]
    fn keeps_the_settled_hands_in_the_result() {
        let player = hand(20);
        let dealer = hand(18);
        let r = settle(player, dealer);
        assert_eq!(r.player_hands, [player]);
        assert_eq!(r.dealer_hand, dealer);
    }

    #[test]
    fn settles_several_hands_and_sums_the_net_win() {
        let mut game = BlackjackGame::new(DEFAULT_RULES).unwrap();
        game.result.player_hands = vec![
            hand(20),
            hand(17),
            hand(19),
            Hand {
                bet: 2.0,
                ..hand(25)
            },
        ];
        game.result.dealer_hand = hand(19);
        game.calculate_results();
        assert_eq!(
            game.result.results,
            [Outcome::Win, Outcome::Loss, Outcome::Push, Outcome::Loss]
        );
        assert_eq!(game.result.net_win, -2.0);
    }

    #[test]
    fn produces_identical_results_from_equal_seeded_rngs() {
        let mut a = BlackjackGame::with_rng(DEFAULT_RULES, create_seeded_rng(42)).unwrap();
        let mut b = BlackjackGame::with_rng(DEFAULT_RULES, create_seeded_rng(42)).unwrap();
        for _ in 0..200 {
            assert_eq!(a.play_hand(), b.play_hand());
        }
        assert_eq!(a.stats(), b.stats());
    }

    #[test]
    fn rng_option_matches_an_equivalent_injected_deck() {
        let mut a = BlackjackGame::with_rng(DEFAULT_RULES, create_seeded_rng(7)).unwrap();
        let deck = Deck::with_rng(DEFAULT_RULES.deck_count, create_seeded_rng(7));
        let mut b = BlackjackGame::with_deck(DEFAULT_RULES, deck).unwrap();
        assert_eq!(a.play_hand().results, b.play_hand().results);
    }

    #[test]
    fn constructs_and_plays_with_an_unseeded_shoe() {
        let mut g = BlackjackGame::new(DEFAULT_RULES).unwrap();
        assert!(!g.play_hand().results.is_empty());
    }

    #[test]
    fn fails_to_construct_without_a_matching_chart() {
        let error = BlackjackGame::new(BlackjackRules {
            deck_count: 3,
            ..DEFAULT_RULES
        })
        .err()
        .unwrap();
        assert!(error.contains("No strategy chart for"), "{error}");
    }

    #[test]
    fn sim_12_dealer_does_not_play_when_every_player_hand_is_a_natural() {
        let r = play_script(DEFAULT_RULES, &["A", "9", "K", "7"], 100);
        assert_eq!(r.dealer_hand.cards.len(), 2);
        assert_eq!(r.results, [Outcome::Blackjack]);
        assert_eq!(r.net_win, 1.5);
    }

    #[test]
    fn sim_01_split_ace_ten_is_not_a_blackjack_and_pushes_dealer_21() {
        let r = play_american(&["A", "6", "A", "5", "K", "Q", "K"]);
        assert_eq!(r.player_hands.len(), 2);
        assert!(r.player_hands.iter().all(|h| !h.is_blackjack));
        assert_eq!(r.dealer_hand.cards.len(), 3);
        assert_eq!(r.dealer_hand.total, 21);
        assert_eq!(r.results, [Outcome::Push, Outcome::Push]);
        assert_eq!(r.net_win, 0.0);
    }

    #[test]
    fn sim_01_split_ace_ten_pays_1_to_1_as_a_win_not_blackjack() {
        let r = play_american(&["A", "6", "A", "4", "K", "Q", "K"]);
        assert_eq!(r.results, [Outcome::Win, Outcome::Win]);
        assert_eq!(r.net_win, 2.0);
        assert!(r.player_hands.iter().all(|h| !h.is_blackjack));
    }

    #[test]
    fn american_dealer_blackjack_ends_the_round_before_the_player_acts() {
        let r = play_american(&["10", "A", "6", "K"]);
        assert_eq!(labels(&r.player_hands[0].cards), ["10", "6"]);
        assert!(r.dealer_hand.is_blackjack);
        assert_eq!(r.results, [Outcome::Loss]);
        assert_eq!(r.net_win, -1.0);
    }

    #[test]
    fn european_deals_the_dealer_second_card_after_the_player_stands() {
        let r = play_european(&["10", "10", "7", "A"]);
        assert_eq!(labels(&r.player_hands[0].cards), ["10", "7"]);
        assert_eq!(labels(&r.dealer_hand.cards), ["10", "A"]);
        assert!(r.dealer_hand.is_blackjack);
        assert_eq!(r.results, [Outcome::Loss]);
        assert_eq!(r.net_win, -1.0);
    }

    #[test]
    fn european_player_acts_before_a_dealer_blackjack_is_known() {
        let r = play_european(&["6", "A", "5", "9", "K"]);
        assert_eq!(r.player_hands[0].total, 20);
        assert!(r.dealer_hand.is_blackjack);
        assert_eq!(r.results, [Outcome::Loss]);
    }

    #[test]
    fn european_player_blackjack_pushes_a_dealer_blackjack() {
        let r = play_european(&["A", "10", "K", "A"]);
        assert_eq!(r.results, [Outcome::Push]);
        assert_eq!(r.net_win, 0.0);
    }

    #[test]
    fn european_player_blackjack_pays_3_to_2_and_the_dealer_draws_only_one_more_card() {
        let r = play_european(&["A", "10", "K", "6"]);
        assert_eq!(r.dealer_hand.cards.len(), 2);
        assert_eq!(r.results, [Outcome::Blackjack]);
        assert_eq!(r.net_win, 1.5);
    }

    #[test]
    fn european_dealer_blackjack_voids_the_surrender_and_takes_the_full_bet() {
        let r = play_european_ls(&["10", "10", "6", "A"]);
        assert!(r.player_hands[0].surrendered);
        assert_eq!(labels(&r.dealer_hand.cards), ["10", "A"]);
        assert_eq!(r.results, [Outcome::Loss]);
        assert_eq!(r.net_win, -1.0);
    }

    #[test]
    fn european_surrender_loses_half_when_the_dealer_has_no_blackjack() {
        let r = play_european_ls(&["10", "10", "6", "5"]);
        assert!(r.player_hands[0].surrendered);
        assert_eq!(r.dealer_hand.cards.len(), 2);
        assert_eq!(r.results, [Outcome::Loss]);
        assert_eq!(r.net_win, -0.5);
    }

    #[test]
    fn european_dealer_draws_no_second_card_when_the_player_busts() {
        let r = play_european(&["10", "10", "6", "K"]);
        assert_eq!(r.player_hands[0].total, 26);
        assert_eq!(r.dealer_hand.cards.len(), 1);
        assert_eq!(r.results, [Outcome::Loss]);
    }

    #[test]
    fn play_shoes_plays_exactly_one_complete_shoe() {
        let deck = Deck::with_rng(6, create_seeded_rng(7));
        let mut game = BlackjackGame::with_deck(DEFAULT_RULES, deck).unwrap();
        play_shoes(&mut game, 1, |_, _| {});
        assert_eq!(game.completed_shoes(), 1);
        assert_eq!(game.stats().total_shoes, 1);
        let hands = game.stats().total_hands;
        assert!((30..=60).contains(&hands), "{hands}");
        assert_eq!(game.deck_mut().remaining_cards(), 312);
    }

    #[test]
    fn play_shoes_calls_the_callback_once_per_completed_shoe() {
        let deck = Deck::with_rng(6, create_seeded_rng(7));
        let mut game = BlackjackGame::with_deck(DEFAULT_RULES, deck).unwrap();
        let mut calls = Vec::new();
        play_shoes(&mut game, 3, |game, completed| {
            assert_eq!(game.completed_shoes(), completed);
            calls.push(completed);
        });
        assert_eq!(calls, [1, 2, 3]);
        assert_eq!(game.stats().total_shoes, 3);
    }

    #[test]
    fn keeps_the_counter_consistent_across_a_mid_round_reshuffle() {
        let rules = BlackjackRules {
            deck_count: 1,
            penetration: 0.0,
            ..DEFAULT_RULES
        };
        let mut deck = Deck::with_rng(1, create_seeded_rng(9));
        deck.load_cards(&cards(&["10", "2", "2", "5"]));
        let mut game = BlackjackGame::with_deck(rules, deck).unwrap();
        let result = game.play_hand().clone();
        let mut dealt: Vec<Card> = result
            .player_hands
            .iter()
            .flat_map(|h| h.cards.to_vec())
            .collect();
        dealt.extend_from_slice(&result.dealer_hand.cards);
        assert!(dealt.len() > 4);
        let hi_lo = |card: &Card| match card.value() {
            10 | 11 => -1,
            2..=6 => 1,
            _ => 0,
        };
        let state = game.card_counter().state();
        assert_eq!(state.cards_dealt as usize, dealt.len());
        assert_eq!(state.running_count, dealt.iter().map(hi_lo).sum::<i32>());
    }

    #[test]
    fn run_simulation_fails_when_already_aborted() {
        let abort = AtomicBool::new(true);
        let mut calls = 0;
        let result = run_simulation(&DEFAULT_RULES, 5, |_, _| calls += 1, &abort);
        assert_eq!(result, Err(SimulationError::Aborted));
        assert_eq!(SimulationError::Aborted.name(), "AbortError");
        assert_eq!(calls, 0);
    }

    #[test]
    fn run_simulation_returns_with_final_progress_100() {
        let abort = AtomicBool::new(false);
        let mut progress = Vec::new();
        let mut last_stats = None;
        let stats = run_simulation(
            &DEFAULT_RULES,
            2,
            |percent, stats| {
                progress.push(percent);
                last_stats = Some(stats.clone());
            },
            &abort,
        )
        .unwrap();
        assert_eq!(stats.total_shoes, 2);
        assert_eq!(progress, [99.0, 100.0]);
        assert_eq!(last_stats, Some(stats));
    }

    #[test]
    fn run_simulation_reports_progress_per_batch() {
        let abort = AtomicBool::new(false);
        let mut progress = Vec::new();
        let stats = run_simulation(
            &DEFAULT_RULES,
            500,
            |percent, _| progress.push(percent),
            &abort,
        )
        .unwrap();
        assert_eq!(stats.total_shoes, 500);
        assert_eq!(progress, [40.0, 80.0, 99.0, 100.0]);
    }

    #[test]
    fn run_simulation_aborts_from_a_progress_callback() {
        let abort = AtomicBool::new(false);
        let mut calls = 0;
        let result = run_simulation(
            &DEFAULT_RULES,
            1000,
            |_, _| {
                calls += 1;
                abort.store(true, Ordering::Relaxed);
            },
            &abort,
        );
        assert_eq!(result, Err(SimulationError::Aborted));
        assert_eq!(calls, 1);
    }

    #[test]
    fn run_simulation_fails_without_a_matching_chart() {
        let abort = AtomicBool::new(false);
        let rules = BlackjackRules {
            deck_count: 3,
            ..DEFAULT_RULES
        };
        match run_simulation(&rules, 1, |_, _| {}, &abort) {
            Err(SimulationError::Failed(message)) => {
                assert!(message.contains("No strategy chart for"), "{message}")
            }
            other => panic!("unexpected result {other:?}"),
        }
    }

    fn build() -> PartialStats {
        let bin = TrueCountStats {
            hands: 4,
            wins: 3,
            losses: 1,
            pushes: 0,
            blackjacks: 0,
            net_winnings: 1.5,
            win_rate: 0.0,
            bet_amount: 0.0,
            total_returns: 3.0,
        };
        PartialStats {
            total_hands: 4,
            total_shoes: 1,
            wins: 2,
            losses: 1,
            pushes: 1,
            net_winnings: 1.5,
            sum_squared_net_win: 4.25,
            true_count_frequency: BTreeMap::from([(2, 4)]),
            true_count_stats: BTreeMap::from([(2, bin)]),
            ..PartialStats::default()
        }
    }

    #[test]
    fn finalize_computes_derived_statistics() {
        let r = finalize_stats(&build());
        assert_close(r.standard_deviation, 0.96014, 0.00005);
        assert_close(
            r.house_edge_standard_error,
            r.standard_deviation / 2.0 * 100.0,
            0.000_000_5,
        );
        assert_close(r.house_edge, -37.5, 0.005);
        assert_close(r.win_rate, 66.667, 0.005);
        assert_eq!(r.true_count_stats[&2].win_rate, 75.0);
        assert_eq!(r.true_count_stats[&2].bet_amount, 2.0);
    }

    #[test]
    fn finalize_keeps_the_raw_counters() {
        let input = build();
        let clone = input.clone();
        let r = finalize_stats(&input);
        assert_eq!(input, clone);
        assert_eq!(
            r.to_partial().true_count_frequency,
            input.true_count_frequency
        );
        let expected_bin = TrueCountStats {
            win_rate: 75.0,
            bet_amount: 2.0,
            ..input.true_count_stats[&2]
        };
        assert_eq!(r.true_count_stats, BTreeMap::from([(2, expected_bin)]));
        assert_eq!(
            (r.total_hands, r.total_shoes, r.wins, r.losses, r.pushes),
            (4, 1, 2, 1, 1)
        );
        assert_eq!((r.net_winnings, r.sum_squared_net_win), (1.5, 4.25));
    }

    #[test]
    fn finalize_returns_zeros_not_nan_for_zero_hands() {
        let r = finalize_stats(&PartialStats::default());
        assert_eq!(r.win_rate, 0.0);
        assert_eq!(r.house_edge, 0.0);
        assert_eq!(r.standard_deviation, 0.0);
        assert_eq!(r.house_edge_standard_error, 0.0);
    }

    #[test]
    fn reports_seeded_per_bin_betting_returns_and_standard_deviation() {
        let mut g = BlackjackGame::with_rng(DEFAULT_RULES, create_seeded_rng(2024)).unwrap();
        play_shoes(&mut g, 2000, |_, _| {});
        let s = g.stats();
        assert!(
            (1.0..=1.3).contains(&s.standard_deviation),
            "{}",
            s.standard_deviation
        );
        assert!(!s.true_count_stats.is_empty());
        for (&true_count, bin) in &s.true_count_stats {
            let bet = calculate_bet_size(true_count);
            assert_eq!(bin.bet_amount, bet);
            assert_close(bin.total_returns, bin.net_winnings * bet, 0.000_000_5);
        }
    }

    #[test]
    fn seeded_stats_are_internally_consistent() {
        let mut g = BlackjackGame::with_rng(DEFAULT_RULES, create_seeded_rng(11)).unwrap();
        play_shoes(&mut g, 200, |_, _| {});
        let s = g.stats();
        assert_eq!(s.total_shoes, 200);
        assert_eq!(s, finalize_stats(&g.partial_stats()));
        assert_eq!(s.wins + s.losses + s.pushes, s.total_hands + s.splits);
        assert_eq!(s.true_count_frequency.values().sum::<u64>(), s.total_hands);
        assert_eq!(
            s.true_count_stats
                .values()
                .map(|bin| bin.hands)
                .sum::<u64>(),
            s.total_hands
        );
        assert_eq!(
            s.true_count_stats.values().map(|bin| bin.wins).sum::<u64>(),
            s.wins
        );
        assert_eq!(
            s.true_count_stats
                .values()
                .map(|bin| bin.blackjacks)
                .sum::<u64>(),
            s.blackjacks
        );
        assert_close(
            s.true_count_stats
                .values()
                .map(|bin| bin.net_winnings)
                .sum::<f64>(),
            s.net_winnings,
            1e-6,
        );
        assert!(s.doubles > 0 && s.splits > 0);
        assert_eq!(s.surrenders, 0);
    }

    // Seeded 200,000-shoe run: house edge and blackjack frequency in percent.
    fn simulate(dealer_hits_soft17: bool) -> (f64, f64) {
        let rules = BlackjackRules {
            peek_style: PeekStyle::American,
            deck_count: 6,
            penetration: 2.0,
            dealer_hits_soft17,
            double_after_split: true,
            resplit_aces: false,
            hit_after_split_aces: false,
            late_surrender: false,
        };
        let mut game = BlackjackGame::with_rng(rules, create_seeded_rng(12345)).unwrap();
        play_shoes(&mut game, 200_000, |_, _| {});
        let stats = game.stats();
        (
            stats.house_edge,
            100.0 * stats.blackjacks as f64 / stats.total_hands as f64,
        )
    }

    #[test]
    fn monte_carlo_h17_house_edge_and_blackjack_frequency_are_in_band() {
        let (edge, bj_pct) = simulate(true);
        assert!((0.52..=0.76).contains(&edge), "H17 edge {edge}");
        assert!((4.4..=4.7).contains(&bj_pct), "H17 blackjack % {bj_pct}");
    }

    #[test]
    fn monte_carlo_s17_house_edge_and_blackjack_frequency_are_in_band() {
        let (edge, bj_pct) = simulate(false);
        assert!((0.31..=0.55).contains(&edge), "S17 edge {edge}");
        assert!((4.4..=4.7).contains(&bj_pct), "S17 blackjack % {bj_pct}");
    }
}
