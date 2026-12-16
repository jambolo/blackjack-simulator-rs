//! The shoe and hand arithmetic.

use crate::card_counter::HiLoCounter;
use crate::rng::{Rng, create_random_rng};
use crate::types::{Card, RANKS, Rank, SUITS};

pub struct Deck {
    built: Vec<Card>,
    built_count: u32,
    cards: Vec<Card>,
    next: usize,
    round_start: usize,
    // In-play cards carried across a mid-round reshuffle (not part of `cards`).
    carried: Vec<Card>,
    // Former in-play cards that became discards after a mid-round reshuffle.
    extra_discards: Vec<Card>,
    mid_round_reshuffled: bool,
    rng: Rng,
}

impl Deck {
    /// A shuffled shoe using an unseeded random source.
    pub fn new(deck_count: u32) -> Self {
        Deck::with_rng(deck_count, create_random_rng())
    }

    pub fn with_rng(deck_count: u32, rng: Rng) -> Self {
        let mut deck = Deck {
            built: Vec::new(),
            built_count: 0,
            cards: Vec::new(),
            next: 0,
            round_start: 0,
            carried: Vec::new(),
            extra_discards: Vec::new(),
            mid_round_reshuffled: false,
            rng,
        };
        deck.build(deck_count);
        deck.restore_all();
        deck.shuffle();
        deck
    }

    fn build(&mut self, deck_count: u32) {
        self.built.clear();
        self.built_count = deck_count;
        for _ in 0..deck_count {
            for suit in SUITS {
                for rank in RANKS {
                    self.built.push(Card::new(suit, rank));
                }
            }
        }
    }

    // Puts every built card back in the shoe (undealt) and clears bookkeeping.
    fn restore_all(&mut self) {
        self.cards.clear();
        self.cards.extend_from_slice(&self.built);
        self.next = 0;
        self.round_start = 0;
        self.carried.clear();
        self.extra_discards.clear();
        self.mid_round_reshuffled = false;
    }

    // Fisher-Yates over cards[from..end)
    fn shuffle_from(&mut self, from: usize) {
        for i in (from + 1..self.cards.len()).rev() {
            let j = from + ((self.rng)() * (i - from + 1) as f64).floor() as usize;
            self.cards.swap(i, j);
        }
    }

    /// Reshuffles the undealt cards in place.
    pub fn shuffle(&mut self) {
        self.shuffle_from(self.next);
    }

    /// Cards dealt before this call are discards; cards dealt after it are in play.
    pub fn start_round(&mut self) {
        if !self.carried.is_empty() {
            self.extra_discards.append(&mut self.carried);
        }
        self.round_start = self.next;
    }

    #[inline]
    pub fn deal(&mut self) -> Card {
        if self.next >= self.cards.len() {
            self.reshuffle_mid_round();
        }
        let card = self.cards[self.next];
        self.next += 1;
        card
    }

    #[cold]
    fn reshuffle_mid_round(&mut self) {
        let mut in_play = std::mem::take(&mut self.carried);
        in_play.extend_from_slice(&self.cards[self.round_start..self.next]);
        let has_discards = self.round_start > 0 || !self.extra_discards.is_empty();
        if has_discards {
            self.cards.truncate(self.round_start);
            self.cards.append(&mut self.extra_discards);
        } else {
            self.cards.clear();
            self.cards.extend_from_slice(&self.built);
        }
        self.carried = in_play;
        self.next = 0;
        self.round_start = 0;
        self.shuffle_from(0);
        self.mid_round_reshuffled = true;
    }

    /// Returns the cards still in play if the shoe was reshuffled mid-round since the last call.
    pub fn take_mid_round_reshuffle(&mut self) -> Option<&[Card]> {
        if self.mid_round_reshuffled {
            self.mid_round_reshuffled = false;
            Some(&self.carried)
        } else {
            None
        }
    }

    /// Replaces undealt cards so `deal()` returns cards[0], cards[1], ... in order.
    pub fn load_cards(&mut self, cards: &[Card]) {
        self.cards.clear();
        self.cards.extend_from_slice(cards);
        self.next = 0;
        self.round_start = 0;
        self.carried.clear();
        self.extra_discards.clear();
        self.mid_round_reshuffled = false;
    }

    pub fn has_enough_cards(&self, count: usize) -> bool {
        self.cards.len() - self.next >= count
    }

    /// True if too few cards remain to play a hand. `penetration` is the minimum number of decks
    /// required, so the minimum number of cards is floor(penetration * 52).
    #[inline]
    pub fn needs_new_shoe(&self, penetration: f64) -> bool {
        ((self.cards.len() - self.next) as f64) < (penetration * 52.0).floor()
    }

    pub fn remaining_cards(&self) -> usize {
        self.cards.len() - self.next
    }

    pub fn reset(&mut self, deck_count: u32) {
        if deck_count != self.built_count {
            self.build(deck_count);
        }
        self.restore_all();
        self.shuffle();
    }
}

/// Deals one card and counts it, recounting the in-play cards after a mid-round reshuffle.
#[inline]
pub fn deal_counted(deck: &mut Deck, counter: &mut HiLoCounter) -> Card {
    let card = deck.deal();
    if let Some(in_play) = deck.take_mid_round_reshuffle() {
        counter.reset(counter.total_decks());
        counter.count_cards(in_play);
    }
    counter.count_card(card);
    card
}

/// Hand total and whether an ace is still counted as 11.
#[inline]
pub fn calculate_hand(cards: &[Card]) -> (u32, bool) {
    let mut total = 0u32;
    let mut aces = 0u32;
    for card in cards {
        if card.rank == Rank::Ace {
            aces += 1;
        }
        total += u32::from(card.value());
    }
    // Convert aces from 11 to 1 while the total exceeds 21
    while total > 21 && aces > 0 {
        total -= 10;
        aces -= 1;
    }
    (total, aces > 0)
}

#[inline]
pub fn is_blackjack(cards: &[Card]) -> bool {
    cards.len() == 2
        && cards.iter().any(|card| card.rank == Rank::Ace)
        && cards.iter().any(|card| card.value() == 10)
}

/// Pair-chart row for a card: ten-value ranks share the "10" row.
pub fn pair_rank(card: Card) -> &'static str {
    match card.rank {
        Rank::Ace => "A",
        Rank::Two => "2",
        Rank::Three => "3",
        Rank::Four => "4",
        Rank::Five => "5",
        Rank::Six => "6",
        Rank::Seven => "7",
        Rank::Eight => "8",
        Rank::Nine => "9",
        Rank::Ten | Rank::Jack | Rank::Queen | Rank::King => "10",
    }
}

#[inline]
pub fn can_split(cards: &[Card]) -> bool {
    cards.len() == 2 && cards[0].value() == cards[1].value()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::create_seeded_rng;
    use crate::types::test_support::{card, cards, labels};

    fn deal_all(deck: &mut Deck) -> Vec<Card> {
        let mut out = Vec::new();
        while deck.remaining_cards() > 0 {
            out.push(deck.deal());
        }
        out
    }

    #[test]
    fn computes_a_hard_total() {
        assert_eq!(calculate_hand(&cards(&["10", "7"])), (17, false));
    }

    #[test]
    fn computes_a_soft_total() {
        assert_eq!(calculate_hand(&cards(&["A", "6"])), (17, true));
    }

    #[test]
    fn treats_two_aces_as_soft_12() {
        assert_eq!(calculate_hand(&cards(&["A", "A"])), (12, true));
    }

    #[test]
    fn treats_two_aces_and_nine_as_soft_21() {
        assert_eq!(calculate_hand(&cards(&["A", "A", "9"])), (21, true));
    }

    #[test]
    fn demotes_an_ace_to_give_hard_17() {
        assert_eq!(calculate_hand(&cards(&["A", "6", "10"])), (17, false));
    }

    #[test]
    fn reports_a_bust_total() {
        assert_eq!(calculate_hand(&cards(&["10", "9", "5"])), (24, false));
    }

    #[test]
    fn returns_0_for_an_empty_hand() {
        assert_eq!(calculate_hand(&[]).0, 0);
    }

    #[test]
    fn blackjack_accepts_ace_king() {
        assert!(is_blackjack(&cards(&["A", "K"])));
    }

    #[test]
    fn blackjack_accepts_king_ace() {
        assert!(is_blackjack(&cards(&["K", "A"])));
    }

    #[test]
    fn blackjack_rejects_three_card_21() {
        assert!(!is_blackjack(&cards(&["A", "5", "5"])));
    }

    #[test]
    fn blackjack_rejects_ten_jack() {
        assert!(!is_blackjack(&cards(&["10", "J"])));
    }

    #[test]
    fn split_allows_eights() {
        assert!(can_split(&cards(&["8", "8"])));
    }

    #[test]
    fn split_allows_king_queen() {
        assert!(can_split(&cards(&["K", "Q"])));
    }

    #[test]
    fn split_allows_ten_jack() {
        assert!(can_split(&cards(&["10", "J"])));
    }

    #[test]
    fn split_rejects_eight_nine() {
        assert!(!can_split(&cards(&["8", "9"])));
    }

    #[test]
    fn split_rejects_three_cards() {
        assert!(!can_split(&cards(&["8", "8", "8"])));
    }

    #[test]
    fn reports_remaining_cards_for_one_and_six_decks() {
        assert_eq!(Deck::new(1).remaining_cards(), 52);
        assert_eq!(Deck::new(6).remaining_cards(), 312);
    }

    #[test]
    fn deals_each_rank_four_times_from_a_single_deck() {
        let mut deck = Deck::new(1);
        let mut counts = [0; 13];
        for _ in 0..52 {
            let dealt = deck.deal();
            counts[RANKS.iter().position(|&rank| rank == dealt.rank).unwrap()] += 1;
        }
        assert_eq!(counts, [4; 13]);
    }

    #[test]
    fn deals_identical_sequences_for_the_same_seeded_rng() {
        let a = deal_all(&mut Deck::with_rng(6, create_seeded_rng(42)));
        let b = deal_all(&mut Deck::with_rng(6, create_seeded_rng(42)));
        assert_eq!(a.len(), 312);
        assert_eq!(a, b);
    }

    #[test]
    fn never_panics_when_the_shoe_runs_out() {
        let mut deck = Deck::with_rng(1, create_seeded_rng(1));
        deck.start_round();
        for _ in 0..52 {
            deck.deal();
        }
        deck.deal();
        deck.deal();
    }

    #[test]
    fn reshuffles_discards_mid_round_and_reports_in_play_cards() {
        let mut deck = Deck::with_rng(1, create_seeded_rng(2));
        deck.start_round();
        let discards = [deck.deal(), deck.deal()];
        deck.start_round();
        let in_play: Vec<Card> = (0..50).map(|_| deck.deal()).collect();
        assert!(deck.take_mid_round_reshuffle().is_none());
        let dealt = deck.deal();
        let reported = deck
            .take_mid_round_reshuffle()
            .expect("reshuffle is reported")
            .to_vec();
        assert_eq!(reported.len(), 50);
        assert_eq!(reported, in_play);
        // Reported once
        assert!(deck.take_mid_round_reshuffle().is_none());
        assert!(discards.contains(&dealt));
        assert_eq!(deck.remaining_cards(), 1);
    }

    #[test]
    fn reshuffles_the_full_shoe_when_a_loaded_script_runs_out_without_discards() {
        let mut deck = Deck::with_rng(1, create_seeded_rng(3));
        deck.load_cards(&cards(&["2", "3", "4"]));
        deck.start_round();
        let dealt = [deck.deal(), deck.deal(), deck.deal()];
        assert!(deck.take_mid_round_reshuffle().is_none());
        deck.deal();
        let reported = deck
            .take_mid_round_reshuffle()
            .expect("reshuffle is reported")
            .to_vec();
        assert_eq!(reported, dealt);
        assert_eq!(deck.remaining_cards(), 51);
    }

    #[test]
    fn deals_the_same_cards_after_reset() {
        let mut deck = Deck::with_rng(1, create_seeded_rng(4));
        let first: Vec<Card> = (0..52).map(|_| deck.deal()).collect();
        deck.reset(1);
        assert_eq!(deck.remaining_cards(), 52);
        let second: Vec<Card> = (0..52).map(|_| deck.deal()).collect();
        for dealt in &second {
            assert!(first.contains(dealt));
        }
        // All 52 cards are distinct
        for (index, dealt) in second.iter().enumerate() {
            assert!(!second[..index].contains(dealt));
        }
    }

    #[test]
    fn deals_loaded_cards_in_order_and_tracks_remaining() {
        let mut deck = Deck::new(1);
        deck.load_cards(&cards(&["A", "K", "5"]));
        assert_eq!(deck.remaining_cards(), 3);
        assert_eq!(deck.deal().rank, Rank::Ace);
        assert_eq!(deck.deal().rank, Rank::King);
        assert_eq!(deck.deal().rank, Rank::Five);
        assert_eq!(deck.remaining_cards(), 0);
    }

    #[test]
    fn does_not_change_the_loaded_input() {
        let mut deck = Deck::new(1);
        let input = cards(&["A", "K", "5"]);
        deck.load_cards(&input);
        deal_all(&mut deck);
        assert_eq!(labels(&input), ["A", "K", "5"]);
    }

    #[test]
    fn restores_a_full_shoe_on_reset() {
        let mut deck = Deck::new(1);
        deck.load_cards(&[card("A")]);
        deck.reset(1);
        assert_eq!(deck.remaining_cards(), 52);
    }

    #[test]
    fn reset_rebuilds_for_a_different_deck_count() {
        let mut deck = Deck::new(1);
        deck.reset(2);
        assert_eq!(deck.remaining_cards(), 104);
    }

    #[test]
    fn needs_new_shoe_below_the_penetration_in_cards() {
        let mut deck = Deck::new(1);
        assert!(deck.has_enough_cards(52));
        assert!(!deck.has_enough_cards(53));
        for _ in 0..26 {
            deck.deal();
        }
        assert!(!deck.needs_new_shoe(0.5));
        deck.deal();
        assert!(deck.needs_new_shoe(0.5));
        assert!(!deck.needs_new_shoe(0.0));
    }

    #[test]
    fn deal_counted_counts_each_card_and_recounts_after_a_reshuffle() {
        let mut deck = Deck::with_rng(1, create_seeded_rng(5));
        let mut counter = HiLoCounter::new(1);
        deck.load_cards(&cards(&["2", "K", "5"]));
        deck.start_round();
        for _ in 0..3 {
            deal_counted(&mut deck, &mut counter);
        }
        assert_eq!(counter.running_count(), 1);
        assert_eq!(counter.state().cards_dealt, 3);

        // The shoe is rebuilt; the three in-play cards and the new card are counted
        let dealt = deal_counted(&mut deck, &mut counter);
        let mut expected = HiLoCounter::new(1);
        expected.count_cards(&cards(&["2", "K", "5"]));
        expected.count_card(dealt);
        assert_eq!(counter.state(), expected.state());
        assert_eq!(counter.state().cards_dealt, 4);
    }

    #[test]
    fn ten_value_cards_share_a_pair_rank() {
        for label in ["10", "J", "Q", "K"] {
            assert_eq!(pair_rank(card(label)), "10");
        }
        assert_eq!(pair_rank(card("A")), "A");
        assert_eq!(pair_rank(card("8")), "8");
    }
}
