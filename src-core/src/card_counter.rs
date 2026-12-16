//! Hi-Lo card counter.

use crate::types::Card;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CounterState {
    pub running_count: i32,
    pub cards_dealt: u32,
    pub decks_remaining: f64,
    pub true_count: f64,
    pub true_count_integer: i32,
}

#[derive(Clone, Debug)]
pub struct HiLoCounter {
    running_count: i32,
    cards_dealt: u32,
    total_decks: u32,
}

impl HiLoCounter {
    pub fn new(total_decks: u32) -> Self {
        HiLoCounter {
            running_count: 0,
            cards_dealt: 0,
            total_decks,
        }
    }

    // Low cards (2-6): +1, neutral (7-9): 0, high (10, J, Q, K, A): -1.
    #[inline]
    fn hi_lo_value(card: Card) -> i32 {
        let value = card.value();
        if value <= 6 {
            1
        } else if value <= 9 {
            0
        } else {
            -1
        }
    }

    #[inline]
    pub fn count_card(&mut self, card: Card) {
        self.running_count += Self::hi_lo_value(card);
        self.cards_dealt += 1;
    }

    pub fn count_cards(&mut self, cards: &[Card]) {
        for &card in cards {
            self.count_card(card);
        }
    }

    pub fn running_count(&self) -> i32 {
        self.running_count
    }

    pub fn total_decks(&self) -> u32 {
        self.total_decks
    }

    /// Estimated decks remaining, never less than 0.5.
    pub fn decks_remaining(&self) -> f64 {
        let cards_remaining = f64::from(self.total_decks) * 52.0 - f64::from(self.cards_dealt);
        (cards_remaining / 52.0).max(0.5)
    }

    /// Running count divided by decks remaining.
    pub fn true_count(&self) -> f64 {
        // Multiplying first leaves one rounding, so whole true counts are exact
        let cards_remaining = f64::from(self.total_decks) * 52.0 - f64::from(self.cards_dealt);
        f64::from(self.running_count) * 52.0 / cards_remaining.max(26.0)
    }

    /// True count floored to an integer (-0.5 -> -1, 1.5 -> 1).
    pub fn true_count_integer(&self) -> i32 {
        self.true_count().floor() as i32
    }

    /// Resets the counter for a new shoe.
    pub fn reset(&mut self, total_decks: u32) {
        self.running_count = 0;
        self.cards_dealt = 0;
        self.total_decks = total_decks;
    }

    /// Current counter state, for debugging.
    pub fn state(&self) -> CounterState {
        CounterState {
            running_count: self.running_count,
            cards_dealt: self.cards_dealt,
            decks_remaining: self.decks_remaining(),
            true_count: self.true_count(),
            true_count_integer: self.true_count_integer(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::test_support::{card, cards};

    fn count_after(label: &str) -> i32 {
        let mut counter = HiLoCounter::new(6);
        counter.count_card(card(label));
        counter.running_count()
    }

    // A counter whose true count is exactly `running_count / 2`.
    fn with_true_count_halves(running_count: i32) -> HiLoCounter {
        HiLoCounter {
            running_count,
            cards_dealt: 0,
            total_decks: 2,
        }
    }

    #[test]
    fn tags_2_through_6_as_plus_1() {
        for label in ["2", "3", "4", "5", "6"] {
            assert_eq!(count_after(label), 1);
        }
    }

    #[test]
    fn tags_7_through_9_as_0() {
        for label in ["7", "8", "9"] {
            assert_eq!(count_after(label), 0);
        }
    }

    #[test]
    fn tags_tens_and_aces_as_minus_1() {
        for label in ["10", "J", "Q", "K", "A"] {
            assert_eq!(count_after(label), -1);
        }
    }

    #[test]
    fn sums_the_running_count_over_a_mixed_sequence() {
        let mut counter = HiLoCounter::new(6);
        counter.count_cards(&cards(&["2", "5", "8", "K", "6", "3"]));
        assert_eq!(counter.running_count(), 3);
    }

    #[test]
    fn computes_decks_remaining_after_26_cards_of_a_6_deck_shoe() {
        let mut counter = HiLoCounter::new(6);
        counter.count_cards(&[card("8"); 26]);
        assert!((counter.decks_remaining() - 5.5).abs() < 0.005);
    }

    #[test]
    fn floors_decks_remaining_at_half_a_deck() {
        let mut counter = HiLoCounter::new(1);
        counter.count_cards(&[card("8"); 52]);
        assert_eq!(counter.decks_remaining(), 0.5);
    }

    #[test]
    fn computes_the_unrounded_true_count() {
        let mut counter = HiLoCounter::new(6);
        counter.count_cards(&[card("5"); 26]);
        assert!((counter.true_count() - 26.0 / 5.5).abs() < 0.005);
    }

    #[test]
    fn resets_the_count_and_cards_dealt() {
        let mut counter = HiLoCounter::new(6);
        counter.count_cards(&[card("5"); 10]);
        counter.reset(6);
        assert_eq!(counter.running_count(), 0);
        assert_eq!(counter.decks_remaining(), 6.0);
    }

    #[test]
    fn floors_the_true_count_to_an_integer() {
        let cases = [
            (-0.5, -1),
            (-1.5, -2),
            (1.5, 1),
            (2.0, 2),
            (-2.0, -2),
            (0.5, 0),
        ];
        for (true_count, expected) in cases {
            let counter = with_true_count_halves((true_count * 2.0) as i32);
            assert_eq!(counter.true_count(), true_count);
            assert_eq!(counter.true_count_integer(), expected);
        }
    }

    #[test]
    fn floors_a_real_true_count() {
        let mut counter = HiLoCounter::new(1);
        counter.count_cards(&[card("2"); 26]);
        assert_eq!(counter.running_count(), 26);
        assert_eq!(counter.decks_remaining(), 0.5);
        assert_eq!(counter.true_count_integer(), 52);
    }

    #[test]
    fn tags_cards_by_value() {
        assert_eq!(count_after("A"), -1);
        assert_eq!(count_after("K"), -1);
        assert_eq!(count_after("9"), 0);
        assert_eq!(count_after("7"), 0);
        assert_eq!(count_after("6"), 1);
        assert_eq!(count_after("2"), 1);
    }

    #[test]
    fn reports_its_state() {
        let mut counter = HiLoCounter::new(2);
        counter.count_cards(&[card("5"); 52]);
        assert_eq!(counter.total_decks(), 2);
        assert_eq!(
            counter.state(),
            CounterState {
                running_count: 52,
                cards_dealt: 52,
                decks_remaining: 1.0,
                true_count: 52.0,
                true_count_integer: 52,
            },
        );
    }

    #[test]
    fn floors_like_integer_division_for_every_count() {
        for total_decks in [1, 2, 6] {
            for remaining in 1..=total_decks * 52 {
                for running_count in -(remaining as i32)..=remaining as i32 {
                    let counter = HiLoCounter {
                        running_count,
                        cards_dealt: total_decks * 52 - remaining,
                        total_decks,
                    };
                    assert_eq!(
                        counter.true_count_integer(),
                        (running_count * 52).div_euclid(remaining.max(26) as i32),
                        "{running_count} with {remaining} cards remaining"
                    );
                }
            }
        }
    }
}
