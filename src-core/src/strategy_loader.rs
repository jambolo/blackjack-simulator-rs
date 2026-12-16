//! Strategy lookup tables and action resolution.

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::strategy_registry::select_chart;
use crate::types::BlackjackRules;

/// Chart action codes, kept verbatim from the strategy files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StrategyAction {
    H,
    S,
    P,
    Dh,
    Ds,
    Rh,
    Rs,
    Rp,
}

impl StrategyAction {
    pub fn from_code(code: &str) -> Option<Self> {
        Some(match code {
            "H" => StrategyAction::H,
            "S" => StrategyAction::S,
            "P" => StrategyAction::P,
            "Dh" => StrategyAction::Dh,
            "Ds" => StrategyAction::Ds,
            "Rh" => StrategyAction::Rh,
            "Rs" => StrategyAction::Rs,
            "Rp" => StrategyAction::Rp,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerAction {
    Hit,
    Stand,
    Double,
    Split,
    Surrender,
}

pub type StrategyRows = BTreeMap<String, BTreeMap<String, StrategyAction>>;

#[derive(Clone, Debug, PartialEq)]
pub struct BasicStrategyData {
    pub name: String,
    pub summary: String,
    pub hard_totals: StrategyRows,
    pub soft_totals: StrategyRows,
    pub pairs: StrategyRows,
}

/// Resolves a chart code to a concrete player action given what is currently allowed.
/// Returns `None` when the code cannot be carried out (split not allowed).
#[inline]
pub fn resolve_action(
    code: StrategyAction,
    can_double: bool,
    can_surrender: bool,
    can_split: bool,
) -> Option<PlayerAction> {
    match code {
        StrategyAction::H => Some(PlayerAction::Hit),
        StrategyAction::S => Some(PlayerAction::Stand),
        StrategyAction::Dh => Some(if can_double {
            PlayerAction::Double
        } else {
            PlayerAction::Hit
        }),
        StrategyAction::Ds => Some(if can_double {
            PlayerAction::Double
        } else {
            PlayerAction::Stand
        }),
        StrategyAction::Rh => Some(if can_surrender {
            PlayerAction::Surrender
        } else {
            PlayerAction::Hit
        }),
        StrategyAction::Rs => Some(if can_surrender {
            PlayerAction::Surrender
        } else {
            PlayerAction::Stand
        }),
        StrategyAction::P => can_split.then_some(PlayerAction::Split),
        StrategyAction::Rp => {
            if can_surrender {
                Some(PlayerAction::Surrender)
            } else {
                can_split.then_some(PlayerAction::Split)
            }
        }
    }
}

const TOTALS: usize = 22;
const UPCARDS: usize = 12;
type Table = [[Option<StrategyAction>; UPCARDS]; TOTALS];

/// Basic strategy as dense tables indexed by total (or pair card value) and dealer upcard
/// (ace = 11). Lookups panic on a missing row or cell; there are no fallbacks.
#[derive(Clone, Debug)]
pub struct OptimizedBasicStrategy {
    name: String,
    hard_totals: Table,
    soft_totals: Table,
    pairs: Table,
}

fn card_index(key: &str) -> Option<usize> {
    if key == "A" {
        Some(11)
    } else {
        key.parse().ok()
    }
}

fn to_table(rows: &StrategyRows, row_index: fn(&str) -> Option<usize>) -> Table {
    let mut table: Table = [[None; UPCARDS]; TOTALS];
    for (key, dealer_actions) in rows {
        let Some(row) = row_index(key).filter(|&row| row < TOTALS) else {
            continue;
        };
        for (dealer, &action) in dealer_actions {
            if let Some(upcard) = card_index(dealer).filter(|&upcard| upcard < UPCARDS) {
                table[row][upcard] = Some(action);
            }
        }
    }
    table
}

impl OptimizedBasicStrategy {
    pub fn new(data: &BasicStrategyData) -> Self {
        OptimizedBasicStrategy {
            name: data.name.clone(),
            hard_totals: to_table(&data.hard_totals, |key| key.parse().ok()),
            soft_totals: to_table(&data.soft_totals, |key| key.parse().ok()),
            pairs: to_table(&data.pairs, card_index),
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// The charts in the layout of the GPU shader: 22 hard, 22 soft and 22 pair rows of 3-bit codes,
    /// upcard 2 in the lowest bits. Missing cells, which play never reaches, stand.
    pub fn packed_rows(&self) -> [u32; 3 * TOTALS] {
        let mut rows = [0; 3 * TOTALS];
        let tables = [&self.hard_totals, &self.soft_totals, &self.pairs];
        for (packed, row) in rows.iter_mut().zip(tables.into_iter().flatten()) {
            for (position, cell) in row[2..].iter().enumerate() {
                let code = cell.unwrap_or(StrategyAction::S) as u32;
                *packed |= code << (3 * position);
            }
        }
        rows
    }

    /// Pair-chart code for a pair of cards of the given value (ace = 11).
    #[inline]
    pub fn pair_code(&self, pair_value: u32, dealer_up_card: u32) -> StrategyAction {
        let cell = self
            .pairs
            .get(pair_value as usize)
            .and_then(|row| row.get(dealer_up_card as usize));
        match cell {
            Some(Some(code)) => *code,
            _ => panic!(
                "Strategy has no pair cell '{pair_value}' for dealer upcard {dealer_up_card}"
            ),
        }
    }

    /// Hard- or soft-chart code for a total.
    #[inline]
    pub fn total_code(&self, total: u32, soft: bool, dealer_up_card: u32) -> StrategyAction {
        let table = if soft {
            &self.soft_totals
        } else {
            &self.hard_totals
        };
        let cell = table
            .get(total as usize)
            .and_then(|row| row.get(dealer_up_card as usize));
        match cell {
            Some(Some(code)) => *code,
            _ => {
                let section = if soft { "soft" } else { "hard" };
                panic!(
                    "Strategy has no {section} cell '{total}' for dealer upcard {dealer_up_card}"
                )
            }
        }
    }
}

/// The lookup tables of the chart matching the rules. Tables are built once per chart.
pub fn get_strategy(rules: &BlackjackRules) -> Result<Arc<OptimizedBasicStrategy>, String> {
    Ok(Arc::clone(&select_chart(rules)?.strategy))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::DEFAULT_RULES;

    const LS: BlackjackRules = BlackjackRules {
        late_surrender: true,
        ..DEFAULT_RULES
    };

    #[test]
    fn packed_rows_hold_every_cell() {
        let strategy = get_strategy(&LS).unwrap();
        let rows = strategy.packed_rows();
        let code = |row: usize, upcard: u32| rows[row] >> (3 * (upcard - 2)) & 7;
        for upcard in 2..=11 {
            for total in 4..=21 {
                let expected = strategy.total_code(total, false, upcard) as u32;
                assert_eq!(code(total as usize, upcard), expected);
            }
            for total in 12..=21 {
                let expected = strategy.total_code(total, true, upcard) as u32;
                assert_eq!(code(TOTALS + total as usize, upcard), expected);
            }
            for value in 2..=11 {
                let expected = strategy.pair_code(value, upcard) as u32;
                assert_eq!(code(2 * TOTALS + value as usize, upcard), expected);
            }
        }
        assert_eq!(code(0, 2), StrategyAction::S as u32);
    }

    #[test]
    fn resolves_every_code() {
        use PlayerAction::{Double, Hit, Split, Stand, Surrender};
        use StrategyAction::{Dh, Ds, H, P, Rh, Rp, Rs, S};
        assert_eq!(resolve_action(H, true, true, true), Some(Hit));
        assert_eq!(resolve_action(S, true, true, true), Some(Stand));
        assert_eq!(resolve_action(Dh, true, false, false), Some(Double));
        assert_eq!(resolve_action(Dh, false, false, false), Some(Hit));
        assert_eq!(resolve_action(Ds, true, false, false), Some(Double));
        assert_eq!(resolve_action(Ds, false, false, false), Some(Stand));
        assert_eq!(resolve_action(Rh, false, true, false), Some(Surrender));
        assert_eq!(resolve_action(Rh, false, false, false), Some(Hit));
        assert_eq!(resolve_action(Rs, false, true, false), Some(Surrender));
        assert_eq!(resolve_action(Rs, false, false, false), Some(Stand));
        assert_eq!(resolve_action(P, false, false, true), Some(Split));
        assert_eq!(resolve_action(P, false, false, false), None);
        assert_eq!(resolve_action(Rp, false, true, true), Some(Surrender));
        assert_eq!(resolve_action(Rp, false, true, false), Some(Surrender));
        assert_eq!(resolve_action(Rp, false, false, true), Some(Split));
        assert_eq!(resolve_action(Rp, false, false, false), None);
        assert_eq!(resolve_action(H, false, false, false), Some(Hit));
    }

    #[test]
    fn parses_action_codes() {
        use StrategyAction::{Dh, Ds, H, P, Rh, Rp, Rs, S};
        let codes = ["H", "S", "P", "Dh", "Ds", "Rh", "Rs", "Rp"];
        assert_eq!(
            codes.map(StrategyAction::from_code),
            [H, S, P, Dh, Ds, Rh, Rs, Rp].map(Some)
        );
        for code in ["X", "h", "", "D", "R"] {
            assert_eq!(StrategyAction::from_code(code), None);
        }
    }

    #[test]
    fn looks_up_codes() {
        let s = get_strategy(&LS).unwrap();
        assert_eq!(s.total_code(17, false, 11), StrategyAction::Rs);
        assert_eq!(s.pair_code(8, 11), StrategyAction::Rp);
        assert_eq!(s.total_code(18, true, 2), StrategyAction::Ds);
        assert_eq!(s.name(), "Basic Strategy - 4-8 decks, H17, DAS, LS");
        // Rows added by the conversion
        assert_eq!(s.total_code(4, false, 10), StrategyAction::H);
        assert_eq!(s.total_code(12, true, 6), StrategyAction::H);
    }

    #[test]
    #[should_panic(expected = "Strategy has no hard cell '25' for dealer upcard 10")]
    fn panics_on_a_missing_total_cell() {
        get_strategy(&LS).unwrap().total_code(25, false, 10);
    }

    #[test]
    #[should_panic(expected = "Strategy has no soft cell '11' for dealer upcard 6")]
    fn panics_on_a_missing_soft_row() {
        get_strategy(&LS).unwrap().total_code(11, true, 6);
    }

    #[test]
    #[should_panic(expected = "Strategy has no pair cell '1' for dealer upcard 6")]
    fn panics_on_a_missing_pair_row() {
        get_strategy(&LS).unwrap().pair_code(1, 6);
    }

    #[test]
    #[should_panic(expected = "Strategy has no pair cell '8' for dealer upcard 1")]
    fn panics_on_a_missing_upcard() {
        get_strategy(&LS).unwrap().pair_code(8, 1);
    }

    #[test]
    fn shares_tables_per_chart() {
        let base = get_strategy(&DEFAULT_RULES).unwrap();
        let single_deck = get_strategy(&BlackjackRules {
            deck_count: 1,
            ..DEFAULT_RULES
        })
        .unwrap();
        let ndas = get_strategy(&BlackjackRules {
            double_after_split: false,
            ..DEFAULT_RULES
        })
        .unwrap();
        assert!(!Arc::ptr_eq(&single_deck, &base));
        assert!(!Arc::ptr_eq(&ndas, &base));
        assert!(Arc::ptr_eq(&get_strategy(&DEFAULT_RULES).unwrap(), &base));
        // Rules that do not select a chart share the tables
        let resplit = get_strategy(&BlackjackRules {
            resplit_aces: true,
            penetration: 1.0,
            ..DEFAULT_RULES
        })
        .unwrap();
        assert!(Arc::ptr_eq(&resplit, &base));
    }

    #[test]
    fn fails_without_a_matching_chart() {
        let error = get_strategy(&BlackjackRules {
            deck_count: 3,
            ..DEFAULT_RULES
        })
        .unwrap_err();
        assert!(error.contains("No strategy chart for"), "{error}");
    }

    #[test]
    fn builds_tables_from_data() {
        let row = |code| {
            BTreeMap::from([
                ("6".to_string(), code),
                ("A".to_string(), StrategyAction::H),
            ])
        };
        let data = BasicStrategyData {
            name: "Test".to_string(),
            summary: String::new(),
            hard_totals: BTreeMap::from([("16".to_string(), row(StrategyAction::S))]),
            soft_totals: BTreeMap::from([("18".to_string(), row(StrategyAction::Ds))]),
            pairs: BTreeMap::from([
                ("A".to_string(), row(StrategyAction::P)),
                ("10".to_string(), row(StrategyAction::S)),
            ]),
        };
        let s = OptimizedBasicStrategy::new(&data);
        assert_eq!(s.name(), "Test");
        assert_eq!(s.total_code(16, false, 6), StrategyAction::S);
        assert_eq!(s.total_code(16, false, 11), StrategyAction::H);
        assert_eq!(s.total_code(18, true, 6), StrategyAction::Ds);
        assert_eq!(s.pair_code(11, 6), StrategyAction::P);
        assert_eq!(s.pair_code(10, 11), StrategyAction::H);
    }
}
