//! Dealer play.

use crate::blackjack_engine::{Deck, calculate_hand, deal_counted, is_blackjack};
use crate::card_counter::HiLoCounter;
use crate::types::{BlackjackRules, Card, Cards, Hand};

#[derive(Clone, Debug)]
pub struct DealerLogic {
    rules: BlackjackRules,
}

impl DealerLogic {
    pub fn new(rules: BlackjackRules) -> Self {
        DealerLogic { rules }
    }

    /// Plays the dealer hand according to house rules, counting every card drawn.
    pub fn play_dealer_hand(
        &self,
        dealer_hand: &mut Hand,
        deck: &mut Deck,
        card_counter: &mut HiLoCounter,
    ) {
        while self.should_dealer_hit(dealer_hand) {
            let card = deal_counted(deck, card_counter);
            dealer_hand.cards.push(card);
            recalculate_hand(dealer_hand);
        }
    }

    /// Dealer hits below 17, and on soft 17 when the rules say so.
    #[inline]
    pub fn should_dealer_hit(&self, dealer_hand: &Hand) -> bool {
        if dealer_hand.total < 17 {
            return true;
        }
        dealer_hand.total == 17 && dealer_hand.soft && self.rules.dealer_hits_soft17
    }

    /// Checks if the dealer has blackjack (for the American-style peek).
    #[inline]
    pub fn has_blackjack(&self, dealer_hand: &Hand) -> bool {
        dealer_hand.cards.len() == 2 && dealer_hand.is_blackjack
    }

    /// Value of the dealer's first (up) card, ace as 11. Panics on an empty hand.
    #[inline]
    pub fn up_card_value(&self, dealer_hand: &Hand) -> u32 {
        match dealer_hand.cards.first() {
            Some(card) => u32::from(card.value()),
            None => panic!("Dealer hand is empty"),
        }
    }

    /// Creates a dealer hand from the given cards.
    pub fn create_hand(&self, cards: &[Card]) -> Hand {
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
            bet: 0.0,
        }
    }
}

fn recalculate_hand(hand: &mut Hand) {
    let (total, soft) = calculate_hand(&hand.cards);
    hand.total = total;
    hand.soft = soft;
    hand.is_blackjack = is_blackjack(&hand.cards);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::DEFAULT_RULES;
    use crate::types::test_support::{cards, labels};

    fn make_hand(total: u32, soft: bool) -> Hand {
        Hand {
            cards: Cards::new(),
            total,
            soft,
            is_blackjack: false,
            doubled: false,
            surrendered: false,
            from_split: false,
            split_aces: false,
            bet: 1.0,
        }
    }

    fn s17() -> DealerLogic {
        DealerLogic::new(BlackjackRules {
            dealer_hits_soft17: false,
            ..DEFAULT_RULES
        })
    }

    fn h17() -> DealerLogic {
        DealerLogic::new(BlackjackRules {
            dealer_hits_soft17: true,
            ..DEFAULT_RULES
        })
    }

    #[test]
    fn s17_hits_hard_16() {
        assert!(s17().should_dealer_hit(&make_hand(16, false)));
    }

    #[test]
    fn s17_stands_on_hard_17() {
        assert!(!s17().should_dealer_hit(&make_hand(17, false)));
    }

    #[test]
    fn s17_stands_on_soft_17() {
        assert!(!s17().should_dealer_hit(&make_hand(17, true)));
    }

    #[test]
    fn s17_stands_on_hard_18() {
        assert!(!s17().should_dealer_hit(&make_hand(18, false)));
    }

    #[test]
    fn s17_stands_on_soft_18() {
        assert!(!s17().should_dealer_hit(&make_hand(18, true)));
    }

    #[test]
    fn h17_hits_hard_16() {
        assert!(h17().should_dealer_hit(&make_hand(16, false)));
    }

    #[test]
    fn h17_stands_on_hard_17() {
        assert!(!h17().should_dealer_hit(&make_hand(17, false)));
    }

    #[test]
    fn h17_hits_soft_17() {
        assert!(h17().should_dealer_hit(&make_hand(17, true)));
    }

    #[test]
    fn h17_stands_on_hard_18() {
        assert!(!h17().should_dealer_hit(&make_hand(18, false)));
    }

    #[test]
    fn h17_stands_on_soft_18() {
        assert!(!h17().should_dealer_hit(&make_hand(18, true)));
    }

    #[test]
    fn creates_hands_and_detects_blackjack() {
        let logic = h17();
        let natural = logic.create_hand(&cards(&["A", "K"]));
        assert_eq!(
            (natural.total, natural.soft, natural.is_blackjack),
            (21, true, true)
        );
        assert!(logic.has_blackjack(&natural));
        assert_eq!(logic.up_card_value(&natural), 11);
        assert_eq!(natural.bet, 0.0);

        let three_cards = logic.create_hand(&cards(&["5", "6", "10"]));
        assert_eq!((three_cards.total, three_cards.soft), (21, false));
        assert!(!logic.has_blackjack(&three_cards));
        assert_eq!(logic.up_card_value(&three_cards), 5);
    }

    #[test]
    #[should_panic(expected = "Dealer hand is empty")]
    fn up_card_of_an_empty_hand_panics() {
        h17().up_card_value(&make_hand(0, false));
    }

    #[test]
    fn plays_the_dealer_hand_and_counts_drawn_cards() {
        let play = |logic: DealerLogic| {
            let mut deck = Deck::new(6);
            deck.load_cards(&cards(&["2", "9", "K"]));
            let mut counter = HiLoCounter::new(6);
            let mut hand = logic.create_hand(&cards(&["A", "6"]));
            logic.play_dealer_hand(&mut hand, &mut deck, &mut counter);
            (hand, counter.state().cards_dealt, counter.running_count())
        };

        let (hand, dealt, running_count) = play(s17());
        assert_eq!(labels(&hand.cards), ["A", "6"]);
        assert_eq!((dealt, running_count), (0, 0));

        // Soft 17 draws 2 for soft 19
        let (hand, dealt, running_count) = play(h17());
        assert_eq!(labels(&hand.cards), ["A", "6", "2"]);
        assert_eq!(
            (hand.total, hand.soft, hand.is_blackjack),
            (19, true, false)
        );
        assert_eq!((dealt, running_count), (1, 1));
    }
}
