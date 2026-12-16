//! Player play: basic-strategy lookups and the resulting actions.

use std::sync::Arc;

use crate::blackjack_engine::{Deck, calculate_hand, can_split, deal_counted, is_blackjack};
use crate::card_counter::HiLoCounter;
use crate::strategy_loader::{
    OptimizedBasicStrategy, PlayerAction, StrategyAction, get_strategy, resolve_action,
};
use crate::types::{BlackjackRules, Card, Cards, Hand, Rank};

/// Player actions counted as they happen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ActionCounts {
    pub surrenders: u64,
    pub doubles: u64,
    pub splits: u64,
}

#[derive(Clone, Debug)]
pub struct PlayerLogic {
    rules: BlackjackRules,
    counts: ActionCounts,
    strategy: Arc<OptimizedBasicStrategy>,
}

impl PlayerLogic {
    /// Fails if no single strategy chart matches the rules.
    pub fn new(rules: BlackjackRules) -> Result<Self, String> {
        Ok(PlayerLogic {
            rules,
            counts: ActionCounts::default(),
            strategy: get_strategy(&rules)?,
        })
    }

    pub fn counts(&self) -> ActionCounts {
        self.counts
    }

    /// Plays all player hands according to basic strategy. `hands` holds the initial hand on entry
    /// and every final hand on return. `dealer_up_card` is the upcard value (ace = 11).
    pub fn play_player_hands(
        &mut self,
        hands: &mut Vec<Hand>,
        dealer_up_card: u32,
        deck: &mut Deck,
        card_counter: &mut HiLoCounter,
    ) {
        let rules = self.rules;
        let up = dealer_up_card;
        let mut split_count = 0;
        let mut current = 0;

        while current < hands.len() {
            let h = hands[current];

            if h.total > 21 || h.surrendered || h.is_blackjack {
                current += 1;
                continue;
            }

            let is_pair = can_split(&h.cards);
            let can_split_hand = is_pair
                && split_count < 3
                && (h.cards[0].rank != Rank::Ace || !h.split_aces || rules.resplit_aces);
            let can_surrender = !h.from_split && h.cards.len() == 2 && rules.late_surrender;
            let can_double = h.cards.len() == 2 && (!h.from_split || rules.double_after_split);

            // Split-ace freeze: only a further split is allowed
            if h.split_aces && !rules.hit_after_split_aces {
                if is_pair
                    && can_split_hand
                    && resolve_action(
                        self.strategy.pair_code(u32::from(h.cards[0].value()), up),
                        can_double,
                        can_surrender,
                        can_split_hand,
                    ) == Some(PlayerAction::Split)
                {
                    perform_split(hands, current, deck, card_counter);
                    split_count += 1;
                    self.counts.splits += 1;
                    continue;
                }
                current += 1;
                continue;
            }

            // Pair chart first
            if is_pair {
                let pair_code = self.strategy.pair_code(u32::from(h.cards[0].value()), up);
                if pair_code == StrategyAction::P || pair_code == StrategyAction::Rp {
                    match resolve_action(pair_code, can_double, can_surrender, can_split_hand) {
                        Some(PlayerAction::Split) => {
                            perform_split(hands, current, deck, card_counter);
                            split_count += 1;
                            self.counts.splits += 1;
                            continue;
                        }
                        Some(PlayerAction::Surrender) => {
                            hands[current].surrendered = true;
                            self.counts.surrenders += 1;
                            current += 1;
                            continue;
                        }
                        _ => {}
                    }
                }
            }

            let action = resolve_action(
                self.strategy.total_code(h.total, h.soft, up),
                can_double,
                can_surrender,
                false,
            );
            let hand = &mut hands[current];
            match action {
                Some(PlayerAction::Surrender) => {
                    hand.surrendered = true;
                    self.counts.surrenders += 1;
                    current += 1;
                }
                Some(PlayerAction::Double) => {
                    hand.doubled = true;
                    hand.bet *= 2.0;
                    draw(hand, deck, card_counter);
                    self.counts.doubles += 1;
                    current += 1;
                }
                Some(PlayerAction::Hit) => {
                    draw(hand, deck, card_counter);
                    if hand.total > 21 {
                        current += 1;
                    }
                }
                _ => current += 1,
            }
        }
    }
}

// Moves the second card to a new hand and deals one card to each.
fn perform_split(
    hands: &mut Vec<Hand>,
    index: usize,
    deck: &mut Deck,
    card_counter: &mut HiLoCounter,
) {
    let hand = &mut hands[index];
    let was_aces = hand.cards[0].rank == Rank::Ace;
    let Some(second_card) = hand.cards.pop() else {
        return;
    };
    let mut new_hand = Hand {
        cards: Cards::from_slice(&[second_card]),
        total: 0,
        soft: false,
        is_blackjack: false,
        doubled: false,
        surrendered: false,
        from_split: true,
        split_aces: was_aces,
        bet: hand.bet,
    };
    hand.from_split = true;
    hand.split_aces = was_aces;

    let card1 = deal_counted(deck, card_counter);
    let card2 = deal_counted(deck, card_counter);
    hand.cards.push(card1);
    new_hand.cards.push(card2);

    recalculate_hand(hand);
    recalculate_hand(&mut new_hand);
    hands.push(new_hand);
}

// Deals one counted card to the hand.
#[inline]
fn draw(hand: &mut Hand, deck: &mut Deck, card_counter: &mut HiLoCounter) {
    let card: Card = deal_counted(deck, card_counter);
    hand.cards.push(card);
    recalculate_hand(hand);
}

#[inline]
fn recalculate_hand(hand: &mut Hand) {
    let (total, soft) = calculate_hand(&hand.cards);
    hand.total = total;
    hand.soft = soft;
    hand.is_blackjack = !hand.from_split && is_blackjack(&hand.cards);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blackjack_engine::pair_rank;
    use crate::rng::create_seeded_rng;
    use crate::types::DEFAULT_RULES;
    use crate::types::test_support::{card, cards, labels};

    const H17: BlackjackRules = DEFAULT_RULES;
    const H17LS: BlackjackRules = BlackjackRules {
        late_surrender: true,
        ..DEFAULT_RULES
    };
    const S17LS: BlackjackRules = BlackjackRules {
        dealer_hits_soft17: false,
        late_surrender: true,
        ..DEFAULT_RULES
    };

    fn hand(ranks: &[&str]) -> Hand {
        let cards = cards(ranks);
        let (total, soft) = calculate_hand(&cards);
        Hand {
            cards: Cards::from_slice(&cards),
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

    fn scripted(ranks: &[&str]) -> Deck {
        let mut deck = Deck::new(6);
        deck.load_cards(&cards(ranks));
        deck
    }

    struct Setup {
        logic: PlayerLogic,
        counter: HiLoCounter,
    }

    fn setup(rules: BlackjackRules) -> Setup {
        Setup {
            logic: PlayerLogic::new(rules).unwrap(),
            counter: HiLoCounter::new(6),
        }
    }

    impl Setup {
        // Plays one initial hand and returns every final hand.
        fn play(&mut self, initial: Hand, dealer_up_card: u32, deck: &mut Deck) -> Vec<Hand> {
            let mut hands = vec![initial];
            self.logic
                .play_player_hands(&mut hands, dealer_up_card, deck, &mut self.counter);
            hands
        }

        fn counts(&self) -> ActionCounts {
            self.logic.counts()
        }
    }

    #[test]
    fn sim_01_split_aces_with_ten_value_draws_are_21_not_blackjack() {
        let mut s = setup(H17);
        let hands = s.play(hand(&["A", "A"]), 6, &mut scripted(&["K", "Q"]));
        assert_eq!(hands.len(), 2);
        for h in &hands {
            assert_eq!(h.cards.len(), 2);
            assert_eq!(h.total, 21);
            assert!(!h.is_blackjack);
            assert!(h.from_split);
            assert!(h.split_aces);
        }
        assert_eq!(s.counts().splits, 1);
    }

    #[test]
    fn sim_02_split_aces_receive_exactly_one_card_each() {
        {
            let mut s = setup(H17);
            let hands = s.play(hand(&["A", "A"]), 6, &mut scripted(&["5", "6"]));
            assert_eq!(hands.len(), 2);
            assert_eq!(labels(&hands[0].cards), ["A", "5"]);
            assert_eq!(labels(&hands[1].cards), ["A", "6"]);
            for h in &hands {
                assert_eq!(h.cards.len(), 2);
                assert!(!h.doubled);
            }
        }
        {
            let mut s = setup(H17);
            let hands = s.play(hand(&["A", "A"]), 6, &mut scripted(&["A", "9"]));
            assert_eq!(hands.len(), 2);
            assert_eq!(labels(&hands[0].cards), ["A", "A"]);
            assert_eq!(labels(&hands[1].cards), ["A", "9"]);
            assert_eq!(s.counts().splits, 1);
        }
        {
            let mut s = setup(BlackjackRules {
                resplit_aces: true,
                ..DEFAULT_RULES
            });
            let hands = s.play(hand(&["A", "A"]), 6, &mut scripted(&["A", "9", "8", "7"]));
            assert_eq!(hands.len(), 3);
            let dealt: Vec<Vec<&str>> = hands.iter().map(|h| labels(&h.cards)).collect();
            assert_eq!(dealt, [["A", "8"], ["A", "9"], ["A", "7"]]);
            assert_eq!(s.counts().splits, 2);
        }
    }

    #[test]
    fn sim_03_resplit_is_allowed_up_to_three_splits() {
        {
            let mut s = setup(H17);
            let mut deck = scripted(&["8", "8", "8", "8", "8", "8"]);
            let hands = s.play(hand(&["8", "8"]), 6, &mut deck);
            assert_eq!(hands.len(), 4);
            for h in &hands {
                assert_eq!(labels(&h.cards), ["8", "8"]);
            }
            assert_eq!(s.counts().splits, 3);
            assert_eq!(deck.remaining_cards(), 0);
        }
        {
            let mut s = setup(H17);
            let mut deck = scripted(&["8", "10", "10", "10"]);
            let hands = s.play(hand(&["8", "8"]), 6, &mut deck);
            assert_eq!(hands.len(), 3);
            assert_eq!(labels(&hands[0].cards), ["8", "10"]);
            assert_eq!(s.counts().splits, 2);
            assert_eq!(deck.remaining_cards(), 0);
        }
    }

    #[test]
    fn sim_04_pair_of_8s_splits_instead_of_surrendering_except_vs_ace_under_h17() {
        for rules in [H17LS, S17LS] {
            for up in [9, 10] {
                let mut s = setup(rules);
                let hands = s.play(hand(&["8", "8"]), up, &mut scripted(&["10", "10"]));
                assert_eq!(hands.len(), 2);
                for h in &hands {
                    assert!(!h.surrendered);
                }
                assert_eq!(s.counts().splits, 1);
            }
        }
        {
            let mut s = setup(H17LS);
            let hands = s.play(hand(&["8", "8"]), 11, &mut scripted(&[]));
            assert_eq!(hands.len(), 1);
            assert!(hands[0].surrendered);
            assert_eq!(s.counts().surrenders, 1);
            assert_eq!(s.counts().splits, 0);
        }
        {
            let mut s = setup(S17LS);
            let hands = s.play(hand(&["8", "8"]), 11, &mut scripted(&["10", "10"]));
            assert_eq!(hands.len(), 2);
            for h in &hands {
                assert!(!h.surrendered);
            }
        }
        {
            let mut s = setup(H17LS);
            let hands = s.play(hand(&["10", "6"]), 10, &mut scripted(&[]));
            assert!(hands[0].surrendered);
        }
    }

    #[test]
    fn sim_05_soft_hands_with_three_or_more_cards_never_double() {
        {
            let mut s = setup(H17);
            let hands = s.play(hand(&["A", "2", "5"]), 5, &mut scripted(&[]));
            assert_eq!(hands.len(), 1);
            assert_eq!(hands[0].cards.len(), 3);
            assert!(!hands[0].doubled);
        }
        {
            let mut s = setup(H17);
            let hands = s.play(hand(&["A", "3", "5"]), 6, &mut scripted(&[]));
            assert_eq!(hands[0].cards.len(), 3);
            assert!(!hands[0].doubled);
        }
        {
            let mut s = setup(H17);
            let hands = s.play(hand(&["A", "2", "4"]), 4, &mut scripted(&["10"]));
            assert_eq!(hands[0].cards.len(), 4);
            assert!(!hands[0].doubled);
        }
    }

    #[test]
    fn sim_06_surrender_only_on_two_card_non_split_hard_hands() {
        {
            let mut s = setup(H17LS);
            let hands = s.play(hand(&["10", "5", "2"]), 11, &mut scripted(&[]));
            assert_eq!(hands[0].cards.len(), 3);
            assert!(!hands[0].surrendered);
        }
        {
            let mut s = setup(H17LS);
            let hands = s.play(hand(&["10", "4", "2"]), 10, &mut scripted(&["5"]));
            assert_eq!(hands[0].cards.len(), 4);
            assert_eq!(hands[0].total, 21);
            assert!(!hands[0].surrendered);
        }
        {
            let mut s = setup(H17LS);
            let mut deck = Deck::with_rng(6, create_seeded_rng(1));
            for x in ["2", "3", "4", "5", "6", "7", "8", "9"] {
                for up in 2..=11 {
                    let hands = s.play(hand(&["A", x]), up, &mut deck);
                    for h in &hands {
                        assert!(!h.surrendered);
                    }
                }
            }
            assert_eq!(s.counts().surrenders, 0);
        }
        {
            let mut s = setup(H17LS);
            let initial = Hand {
                from_split: true,
                ..hand(&["8", "8"])
            };
            let hands = s.play(initial, 11, &mut scripted(&["10", "10"]));
            assert_eq!(hands.len(), 2);
            for h in &hands {
                assert!(!h.surrendered);
            }
            assert_eq!(s.counts().splits, 1);
        }
    }

    #[test]
    fn sim_16_ten_value_cards_share_pair_rank_and_pair_of_tens_stands() {
        for r in ["10", "J", "Q", "K"] {
            assert_eq!(pair_rank(card(r)), "10");
        }
        assert_eq!(pair_rank(card("A")), "A");
        assert_eq!(pair_rank(card("8")), "8");
        let strategy = get_strategy(&DEFAULT_RULES).unwrap();
        assert_eq!(
            strategy.pair_code(u32::from(card("J").value()), 6),
            StrategyAction::S
        );

        let mut s = setup(H17);
        let hands = s.play(hand(&["J", "Q"]), 6, &mut scripted(&[]));
        assert_eq!(hands.len(), 1);
        assert_eq!(hands[0].cards.len(), 2);
        assert_eq!(hands[0].total, 20);
        assert_eq!(s.counts().splits, 0);
    }

    #[test]
    fn doubling_doubles_the_bet_and_draws_one_card() {
        let mut s = setup(H17);
        let hands = s.play(hand(&["6", "5"]), 6, &mut scripted(&["2", "10"]));
        assert_eq!(hands.len(), 1);
        assert_eq!(labels(&hands[0].cards), ["6", "5", "2"]);
        assert!(hands[0].doubled);
        assert_eq!(hands[0].bet, 2.0);
        assert_eq!(
            s.counts(),
            ActionCounts {
                surrenders: 0,
                doubles: 1,
                splits: 0
            }
        );
        assert_eq!(s.counter.state().cards_dealt, 1);
    }

    #[test]
    fn fails_without_a_matching_chart() {
        let error = PlayerLogic::new(BlackjackRules {
            deck_count: 3,
            ..DEFAULT_RULES
        })
        .unwrap_err();
        assert!(error.contains("No strategy chart for"), "{error}");
    }
}
