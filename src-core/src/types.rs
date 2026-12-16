//! Rules, cards, hands and statistics shared by the core and the UI protocol.

use std::collections::BTreeMap;

use serde::ser::SerializeMap;
use serde::{Deserialize, Serialize, Serializer};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PeekStyle {
    American,
    European,
}

pub const PEEK_STYLES: [PeekStyle; 2] = [PeekStyle::American, PeekStyle::European];

impl PeekStyle {
    pub fn as_str(self) -> &'static str {
        match self {
            PeekStyle::American => "american",
            PeekStyle::European => "european",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BlackjackRules {
    pub peek_style: PeekStyle,
    /// 1, 2 or 6.
    pub deck_count: u32,
    /// Decks remaining at reshuffle (0.5, 1, 1.5 or 2), not a fraction of the shoe.
    #[serde(serialize_with = "js_number")]
    pub penetration: f64,
    pub dealer_hits_soft17: bool,
    pub double_after_split: bool,
    pub resplit_aces: bool,
    pub hit_after_split_aces: bool,
    pub late_surrender: bool,
}

pub const DEFAULT_RULES: BlackjackRules = BlackjackRules {
    peek_style: PeekStyle::American,
    deck_count: 6,
    penetration: 2.0,
    dealer_hits_soft17: true,
    double_after_split: true,
    resplit_aces: false,
    hit_after_split_aces: false,
    late_surrender: false,
};

impl Default for BlackjackRules {
    fn default() -> Self {
        DEFAULT_RULES
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SimulationConfig {
    pub shoe_count: u64,
}

pub const DEFAULT_SIMULATION_CONFIG: SimulationConfig = SimulationConfig {
    shoe_count: 100_000,
};

impl Default for SimulationConfig {
    fn default() -> Self {
        DEFAULT_SIMULATION_CONFIG
    }
}

pub const DECK_COUNTS: [u32; 3] = [1, 2, 6];

/// Penetrations allowed for a deck count; empty for an unsupported count.
pub fn valid_penetrations(deck_count: u32) -> &'static [f64] {
    match deck_count {
        1 => &[0.5],
        2 => &[0.5, 1.0],
        6 => &[0.5, 1.0, 1.5, 2.0],
        _ => &[],
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Suit {
    Hearts,
    Diamonds,
    Clubs,
    Spades,
}

pub const SUITS: [Suit; 4] = [Suit::Hearts, Suit::Diamonds, Suit::Clubs, Suit::Spades];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rank {
    Ace,
    Two,
    Three,
    Four,
    Five,
    Six,
    Seven,
    Eight,
    Nine,
    Ten,
    Jack,
    Queen,
    King,
}

pub const RANKS: [Rank; 13] = [
    Rank::Ace,
    Rank::Two,
    Rank::Three,
    Rank::Four,
    Rank::Five,
    Rank::Six,
    Rank::Seven,
    Rank::Eight,
    Rank::Nine,
    Rank::Ten,
    Rank::Jack,
    Rank::Queen,
    Rank::King,
];

impl Rank {
    /// Blackjack value: 11 for an ace, 10 for face cards.
    pub const fn value(self) -> u8 {
        match self {
            Rank::Ace => 11,
            Rank::Two => 2,
            Rank::Three => 3,
            Rank::Four => 4,
            Rank::Five => 5,
            Rank::Six => 6,
            Rank::Seven => 7,
            Rank::Eight => 8,
            Rank::Nine => 9,
            Rank::Ten | Rank::Jack | Rank::Queen | Rank::King => 10,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Card {
    pub suit: Suit,
    pub rank: Rank,
}

impl Card {
    pub const fn new(suit: Suit, rank: Rank) -> Self {
        Card { suit, rank }
    }

    #[inline]
    pub const fn value(self) -> u8 {
        self.rank.value()
    }
}

const MAX_HAND_CARDS: usize = 24;

/// Fixed-capacity card list, so hands never allocate in the per-round path.
#[derive(Clone, Copy)]
pub struct Cards {
    items: [Card; MAX_HAND_CARDS],
    len: u8,
}

impl Cards {
    pub const fn new() -> Self {
        Cards {
            items: [Card::new(Suit::Hearts, Rank::Ace); MAX_HAND_CARDS],
            len: 0,
        }
    }

    pub fn from_slice(cards: &[Card]) -> Self {
        let mut list = Cards::new();
        for &card in cards {
            list.push(card);
        }
        list
    }

    #[inline]
    pub fn push(&mut self, card: Card) {
        self.items[self.len as usize] = card;
        self.len += 1;
    }

    #[inline]
    pub fn pop(&mut self) -> Option<Card> {
        if self.len == 0 {
            return None;
        }
        self.len -= 1;
        Some(self.items[self.len as usize])
    }
}

impl Default for Cards {
    fn default() -> Self {
        Cards::new()
    }
}

impl std::ops::Deref for Cards {
    type Target = [Card];

    #[inline]
    fn deref(&self) -> &[Card] {
        &self.items[..self.len as usize]
    }
}

impl std::fmt::Debug for Cards {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

impl PartialEq for Cards {
    fn eq(&self, other: &Self) -> bool {
        **self == **other
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hand {
    pub cards: Cards,
    pub total: u32,
    /// True if the hand contains an ace counted as 11.
    pub soft: bool,
    pub is_blackjack: bool,
    pub doubled: bool,
    pub surrendered: bool,
    pub from_split: bool,
    pub split_aces: bool,
    pub bet: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Win,
    Loss,
    Push,
    Blackjack,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GameResult {
    pub player_hands: Vec<Hand>,
    pub dealer_hand: Hand,
    pub results: Vec<Outcome>,
    pub net_win: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrueCountStats {
    pub hands: u64,
    pub wins: u64,
    pub losses: u64,
    pub pushes: u64,
    pub blackjacks: u64,
    #[serde(serialize_with = "js_number")]
    pub net_winnings: f64,
    #[serde(serialize_with = "js_number")]
    pub win_rate: f64,
    #[serde(serialize_with = "js_number")]
    pub bet_amount: f64,
    #[serde(serialize_with = "js_number")]
    pub total_returns: f64,
}

/// Raw counters, without derived values. Workers report these and `finalize_stats` derives the rest.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PartialStats {
    pub total_hands: u64,
    pub total_shoes: u64,
    pub wins: u64,
    pub losses: u64,
    pub pushes: u64,
    pub blackjacks: u64,
    pub surrenders: u64,
    pub doubles: u64,
    pub splits: u64,
    #[serde(serialize_with = "js_number")]
    pub net_winnings: f64,
    #[serde(serialize_with = "js_number")]
    pub sum_squared_net_win: f64,
    #[serde(serialize_with = "js_keyed_map")]
    pub true_count_frequency: BTreeMap<i32, u64>,
    #[serde(serialize_with = "js_keyed_map")]
    pub true_count_stats: BTreeMap<i32, TrueCountStats>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SimulationStats {
    pub total_hands: u64,
    pub total_shoes: u64,
    pub wins: u64,
    pub losses: u64,
    pub pushes: u64,
    pub blackjacks: u64,
    pub surrenders: u64,
    pub doubles: u64,
    pub splits: u64,
    #[serde(serialize_with = "js_number")]
    pub net_winnings: f64,
    #[serde(serialize_with = "js_number")]
    pub sum_squared_net_win: f64,
    #[serde(serialize_with = "js_keyed_map")]
    pub true_count_frequency: BTreeMap<i32, u64>,
    #[serde(serialize_with = "js_keyed_map")]
    pub true_count_stats: BTreeMap<i32, TrueCountStats>,
    #[serde(serialize_with = "js_number")]
    pub win_rate: f64,
    #[serde(serialize_with = "js_number")]
    pub house_edge: f64,
    #[serde(serialize_with = "js_number")]
    pub standard_deviation: f64,
    #[serde(serialize_with = "js_number")]
    pub house_edge_standard_error: f64,
}

impl SimulationStats {
    /// The raw counters, dropping the derived values.
    pub fn to_partial(&self) -> PartialStats {
        PartialStats {
            total_hands: self.total_hands,
            total_shoes: self.total_shoes,
            wins: self.wins,
            losses: self.losses,
            pushes: self.pushes,
            blackjacks: self.blackjacks,
            surrenders: self.surrenders,
            doubles: self.doubles,
            splits: self.splits,
            net_winnings: self.net_winnings,
            sum_squared_net_win: self.sum_squared_net_win,
            true_count_frequency: self.true_count_frequency.clone(),
            true_count_stats: self.true_count_stats.clone(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SimulationTask {
    pub rules: BlackjackRules,
    pub target_shoes: u64,
    pub worker_id: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub enum WorkerMessage {
    Start {
        worker_id: usize,
        target_shoes: u64,
    },
    Progress {
        worker_id: usize,
        progress: f64,
        partial_stats: PartialStats,
    },
    Complete {
        worker_id: usize,
        partial_stats: PartialStats,
    },
    Error {
        worker_id: usize,
        error: String,
    },
}

/// Serializes a float the way JavaScript prints it: whole values carry no fraction.
pub fn js_number<S: Serializer>(value: &f64, serializer: S) -> Result<S::Ok, S::Error> {
    const MAX_SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;
    if value.fract() == 0.0 && value.abs() <= MAX_SAFE_INTEGER {
        serializer.serialize_i64(*value as i64)
    } else {
        serializer.serialize_f64(*value)
    }
}

// JavaScript object key order: non-negative integer keys ascending, then the rest.
fn js_keyed_map<S: Serializer, V: Serialize>(
    map: &BTreeMap<i32, V>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    let mut out = serializer.serialize_map(Some(map.len()))?;
    for (key, value) in map.range(0..) {
        out.serialize_entry(key, value)?;
    }
    for (key, value) in map.range(..0) {
        out.serialize_entry(key, value)?;
    }
    out.end()
}

#[cfg(test)]
pub(crate) mod test_support {
    use super::{Card, RANKS, Rank, Suit};

    const LABELS: [&str; 13] = [
        "A", "2", "3", "4", "5", "6", "7", "8", "9", "10", "J", "Q", "K",
    ];

    /// Rank for its label ("A", "2" to "10", "J", "Q", "K").
    pub(crate) fn rank(label: &str) -> Rank {
        let index = LABELS
            .iter()
            .position(|&l| l == label)
            .expect("unknown rank label");
        RANKS[index]
    }

    /// Label of a rank.
    pub(crate) fn label(rank: Rank) -> &'static str {
        let index = RANKS
            .iter()
            .position(|&r| r == rank)
            .expect("rank is listed");
        LABELS[index]
    }

    /// A spade of the given rank.
    pub(crate) fn card(label: &str) -> Card {
        Card::new(Suit::Spades, rank(label))
    }

    pub(crate) fn cards(labels: &[&str]) -> Vec<Card> {
        labels.iter().map(|l| card(l)).collect()
    }

    /// Rank labels of the cards, in order.
    pub(crate) fn labels(cards: &[Card]) -> Vec<&'static str> {
        cards.iter().map(|c| label(c.rank)).collect()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::test_support::{card, cards};
    use super::*;

    fn sample_partial() -> PartialStats {
        let bin = TrueCountStats {
            hands: 4,
            wins: 3,
            losses: 1,
            pushes: 0,
            blackjacks: 1,
            net_winnings: 2.5,
            win_rate: 75.0,
            bet_amount: 0.5,
            total_returns: 3.0,
        };
        PartialStats {
            total_hands: 10,
            total_shoes: 1,
            wins: 5,
            losses: 4,
            pushes: 1,
            blackjacks: 1,
            surrenders: 2,
            doubles: 3,
            splits: 4,
            net_winnings: -1.5,
            sum_squared_net_win: 12.0,
            true_count_frequency: BTreeMap::from([(-3, 1), (-1, 2), (0, 3), (2, 4)]),
            true_count_stats: BTreeMap::from([(-1, bin), (0, bin), (10, bin), (2, bin)]),
        }
    }

    #[test]
    fn rules_serialize_with_camel_case_keys_in_declaration_order() {
        assert_eq!(
            serde_json::to_string(&DEFAULT_RULES).unwrap(),
            concat!(
                r#"{"peekStyle":"american","deckCount":6,"penetration":2,"dealerHitsSoft17":true,"#,
                r#""doubleAfterSplit":true,"resplitAces":false,"hitAfterSplitAces":false,"lateSurrender":false}"#,
            ),
        );
    }

    #[test]
    fn rules_serialize_fractional_penetration_and_european_peek() {
        let rules = BlackjackRules {
            peek_style: PeekStyle::European,
            deck_count: 1,
            penetration: 0.5,
            ..DEFAULT_RULES
        };
        let value = serde_json::to_value(rules).unwrap();
        assert_eq!(value["peekStyle"], json!("european"));
        assert_eq!(value["deckCount"], json!(1));
        assert_eq!(serde_json::to_string(&value["penetration"]).unwrap(), "0.5");
    }

    #[test]
    fn rules_round_trip_through_json() {
        let rules = BlackjackRules {
            peek_style: PeekStyle::European,
            penetration: 1.5,
            late_surrender: true,
            ..DEFAULT_RULES
        };
        let text = serde_json::to_string(&rules).unwrap();
        assert_eq!(
            serde_json::from_str::<BlackjackRules>(&text).unwrap(),
            rules
        );
        // A whole penetration is written as an integer and read back as a float
        let text = serde_json::to_string(&DEFAULT_RULES).unwrap();
        assert_eq!(
            serde_json::from_str::<BlackjackRules>(&text).unwrap(),
            DEFAULT_RULES
        );
    }

    #[test]
    fn defaults_have_expected_values() {
        assert_eq!(BlackjackRules::default(), DEFAULT_RULES);
        let expected = BlackjackRules {
            peek_style: PeekStyle::American,
            deck_count: 6,
            penetration: 2.0,
            dealer_hits_soft17: true,
            double_after_split: true,
            resplit_aces: false,
            hit_after_split_aces: false,
            late_surrender: false,
        };
        assert_eq!(DEFAULT_RULES, expected);
        assert_eq!(SimulationConfig::default(), DEFAULT_SIMULATION_CONFIG);
        assert_eq!(
            serde_json::to_string(&DEFAULT_SIMULATION_CONFIG).unwrap(),
            r#"{"shoeCount":100000}"#
        );
    }

    #[test]
    fn peek_style_names_match_serialization() {
        for style in PEEK_STYLES {
            assert_eq!(serde_json::to_value(style).unwrap(), json!(style.as_str()));
            assert_eq!(
                serde_json::from_value::<PeekStyle>(json!(style.as_str())).unwrap(),
                style
            );
        }
        assert_eq!(PeekStyle::American.as_str(), "american");
        assert_eq!(PeekStyle::European.as_str(), "european");
    }

    #[test]
    fn valid_penetrations_depend_on_deck_count() {
        assert_eq!(valid_penetrations(1), &[0.5]);
        assert_eq!(valid_penetrations(2), &[0.5, 1.0]);
        assert_eq!(valid_penetrations(6), &[0.5, 1.0, 1.5, 2.0]);
        assert!(valid_penetrations(3).is_empty());
        for deck_count in DECK_COUNTS {
            assert!(!valid_penetrations(deck_count).is_empty());
        }
    }

    #[test]
    fn rank_values_follow_blackjack_rules() {
        let values: Vec<u8> = RANKS.iter().map(|rank| rank.value()).collect();
        assert_eq!(values, [11, 2, 3, 4, 5, 6, 7, 8, 9, 10, 10, 10, 10]);
        assert_eq!(Card::new(Suit::Clubs, Rank::King).value(), 10);
        assert_eq!(SUITS.len(), 4);
    }

    #[test]
    fn cards_list_pushes_pops_and_compares_by_content() {
        let mut list = Cards::new();
        assert!(list.is_empty());
        assert_eq!(list.pop(), None);
        list.push(card("A"));
        list.push(card("K"));
        assert_eq!(list.len(), 2);
        assert_eq!(&*list, cards(&["A", "K"]).as_slice());
        assert_eq!(list, Cards::from_slice(&cards(&["A", "K"])));
        assert_eq!(list.pop(), Some(card("K")));
        assert_eq!(list, Cards::from_slice(&cards(&["A"])));
        assert_ne!(list, Cards::default());
        assert_eq!(format!("{:?}", Cards::default()), "[]");
    }

    #[test]
    fn js_number_writes_whole_floats_as_integers() {
        let write = |value: f64| {
            serde_json::to_string(&js_number(&value, serde_json::value::Serializer).unwrap())
                .unwrap()
        };
        assert_eq!(write(2.0), "2");
        assert_eq!(write(-3.0), "-3");
        assert_eq!(write(0.0), "0");
        assert_eq!(write(-0.0), "0");
        assert_eq!(write(0.5), "0.5");
        assert_eq!(write(-37.5), "-37.5");
        assert_eq!(write(9_007_199_254_740_991.0), "9007199254740991");
        // Above the safe integer range the value stays a float
        assert!(
            js_number(&1e300, serde_json::value::Serializer)
                .unwrap()
                .is_f64()
        );
    }

    #[test]
    fn stats_serialize_with_camel_case_keys_in_declaration_order() {
        assert_eq!(
            serde_json::to_string(&SimulationStats::default()).unwrap(),
            concat!(
                r#"{"totalHands":0,"totalShoes":0,"wins":0,"losses":0,"pushes":0,"blackjacks":0,"surrenders":0,"#,
                r#""doubles":0,"splits":0,"netWinnings":0,"sumSquaredNetWin":0,"trueCountFrequency":{},"#,
                r#""trueCountStats":{},"winRate":0,"houseEdge":0,"standardDeviation":0,"houseEdgeStandardError":0}"#,
            ),
        );
        assert_eq!(
            serde_json::to_string(&PartialStats::default()).unwrap(),
            concat!(
                r#"{"totalHands":0,"totalShoes":0,"wins":0,"losses":0,"pushes":0,"blackjacks":0,"surrenders":0,"#,
                r#""doubles":0,"splits":0,"netWinnings":0,"sumSquaredNetWin":0,"trueCountFrequency":{},"#,
                r#""trueCountStats":{}}"#,
            ),
        );
    }

    #[test]
    fn true_count_stats_serialize_with_js_numbers() {
        let bin = sample_partial().true_count_stats[&0];
        assert_eq!(
            serde_json::to_string(&bin).unwrap(),
            concat!(
                r#"{"hands":4,"wins":3,"losses":1,"pushes":0,"blackjacks":1,"netWinnings":2.5,"winRate":75,"#,
                r#""betAmount":0.5,"totalReturns":3}"#,
            ),
        );
    }

    #[test]
    fn map_keys_are_integers_with_non_negative_keys_first() {
        let text = serde_json::to_string(&sample_partial()).unwrap();
        assert!(
            text.contains(r#""trueCountFrequency":{"0":3,"2":4,"-3":1,"-1":2}"#),
            "{text}"
        );
        assert!(
            text.contains(r#""netWinnings":-1.5,"sumSquaredNetWin":12,"#),
            "{text}"
        );

        // Keys in document order
        let stats_start = text.find(r#""trueCountStats""#).unwrap();
        let mut keys = Vec::new();
        for key in ["\"0\":{", "\"2\":{", "\"10\":{", "\"-1\":{"] {
            keys.push(stats_start + text[stats_start..].find(key).unwrap());
        }
        assert!(keys.is_sorted(), "{text}");
    }

    #[test]
    fn stats_round_trip_through_json() {
        let partial = sample_partial();
        let text = serde_json::to_string(&partial).unwrap();
        assert_eq!(
            serde_json::from_str::<PartialStats>(&text).unwrap(),
            partial
        );

        let value: Value = serde_json::from_str(&text).unwrap();
        let keys: Vec<&String> = value["trueCountFrequency"]
            .as_object()
            .unwrap()
            .keys()
            .collect();
        assert_eq!(keys.len(), 4);
        assert_eq!(value["trueCountFrequency"]["-3"], json!(1));
    }

    #[test]
    fn to_partial_keeps_the_raw_counters() {
        let partial = sample_partial();
        let stats = SimulationStats {
            total_hands: partial.total_hands,
            total_shoes: partial.total_shoes,
            wins: partial.wins,
            losses: partial.losses,
            pushes: partial.pushes,
            blackjacks: partial.blackjacks,
            surrenders: partial.surrenders,
            doubles: partial.doubles,
            splits: partial.splits,
            net_winnings: partial.net_winnings,
            sum_squared_net_win: partial.sum_squared_net_win,
            true_count_frequency: partial.true_count_frequency.clone(),
            true_count_stats: partial.true_count_stats.clone(),
            win_rate: 55.5,
            house_edge: 15.0,
            standard_deviation: 1.1,
            house_edge_standard_error: 0.3,
        };
        assert_eq!(stats.to_partial(), partial);
    }
}
