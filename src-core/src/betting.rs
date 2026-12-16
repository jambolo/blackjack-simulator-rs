//! Bet spread and the betting-returns summary.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::types::{TrueCountStats, js_number};

/// Bet in units for a true count. The single source of the spread.
pub fn calculate_bet_size(true_count: i32) -> f64 {
    if true_count <= -3 {
        0.0
    } else if true_count <= 0 {
        0.5
    } else if true_count <= 4 {
        f64::from(true_count)
    } else {
        8.0
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BettingColumn {
    pub label: String,
    #[serde(serialize_with = "js_number")]
    pub bet_amount: f64,
    pub hands: u64,
    #[serde(serialize_with = "js_number")]
    pub total_returns: f64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BettingSummary {
    pub columns: Vec<BettingColumn>,
    #[serde(serialize_with = "js_number")]
    pub total_returns: f64,
    pub total_rounds: u64,
    #[serde(serialize_with = "js_number")]
    pub avg_return_per_round: f64,
}

/// One column per true count, with counts <= -3 and >= 9 aggregated into one column each.
pub fn summarize_betting_returns(
    true_count_stats: &BTreeMap<i32, TrueCountStats>,
) -> BettingSummary {
    let mut total_returns = 0.0;
    let mut total_rounds = 0;
    let mut low = BettingColumn {
        label: "≤ -3".to_string(),
        bet_amount: calculate_bet_size(-3),
        hands: 0,
        total_returns: 0.0,
    };
    let mut high = BettingColumn {
        label: "≥ 9".to_string(),
        bet_amount: calculate_bet_size(9),
        hands: 0,
        total_returns: 0.0,
    };
    let mut has_low = false;
    let mut has_high = false;
    let mut middle = Vec::new();

    for (&tc, bin) in true_count_stats {
        total_returns += bin.total_returns;
        total_rounds += bin.hands;
        if tc <= -3 {
            has_low = true;
            low.hands += bin.hands;
            low.total_returns += bin.total_returns;
        } else if tc >= 9 {
            has_high = true;
            high.hands += bin.hands;
            high.total_returns += bin.total_returns;
        } else {
            middle.push(BettingColumn {
                label: tc.to_string(),
                bet_amount: calculate_bet_size(tc),
                hands: bin.hands,
                total_returns: bin.total_returns,
            });
        }
    }

    let mut columns = Vec::with_capacity(middle.len() + 2);
    if has_low {
        columns.push(low);
    }
    columns.append(&mut middle);
    if has_high {
        columns.push(high);
    }
    BettingSummary {
        columns,
        total_returns,
        total_rounds,
        avg_return_per_round: if total_rounds > 0 {
            total_returns / total_rounds as f64
        } else {
            0.0
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bin(hands: u64, total_returns: f64) -> TrueCountStats {
        TrueCountStats {
            hands,
            total_returns,
            ..TrueCountStats::default()
        }
    }

    #[test]
    fn maps_true_counts_to_bet_sizes() {
        let inputs = [-10, -3, -2, -1, 0, 1, 2, 3, 4, 5, 8, 9, 20];
        let expected = [
            0.0, 0.0, 0.5, 0.5, 0.5, 1.0, 2.0, 3.0, 4.0, 8.0, 8.0, 8.0, 8.0,
        ];
        assert_eq!(inputs.map(calculate_bet_size), expected);
    }

    #[test]
    fn groups_tails_and_totals_all_bins() {
        let stats = BTreeMap::from([
            (-5, bin(10, -4.0)),
            (-3, bin(20, 3.0)),
            (0, bin(30, 7.0)),
            (2, bin(40, 11.0)),
            (9, bin(50, 13.0)),
            (12, bin(60, 17.0)),
        ]);
        let s = summarize_betting_returns(&stats);
        let labels: Vec<&str> = s.columns.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(labels, ["≤ -3", "0", "2", "≥ 9"]);
        let bets: Vec<f64> = s.columns.iter().map(|c| c.bet_amount).collect();
        assert_eq!(bets, [0.0, 0.5, 2.0, 8.0]);
        assert_eq!(s.columns[0].hands, 30);
        assert_eq!(s.columns[0].total_returns, -1.0);
        assert_eq!(s.columns[3].hands, 110);
        assert_eq!(s.columns[3].total_returns, 30.0);
        assert_eq!(s.total_returns, 47.0);
        assert_eq!(s.total_rounds, 210);
        assert!((s.avg_return_per_round - 47.0 / 210.0).abs() < 0.005);
    }

    #[test]
    fn handles_empty() {
        let s = summarize_betting_returns(&BTreeMap::new());
        assert!(s.columns.is_empty());
        assert_eq!(s.total_returns, 0.0);
        assert_eq!(s.total_rounds, 0);
        assert_eq!(s.avg_return_per_round, 0.0);
        assert_eq!(s, BettingSummary::default());
    }

    #[test]
    fn summary_serializes_with_camel_case_keys() {
        let s = summarize_betting_returns(&BTreeMap::from([(1, bin(4, 2.0))]));
        assert_eq!(
            serde_json::to_string(&s).unwrap(),
            concat!(
                r#"{"columns":[{"label":"1","betAmount":1,"hands":4,"totalReturns":2}],"#,
                r#""totalReturns":2,"totalRounds":4,"avgReturnPerRound":0.5}"#,
            ),
        );
    }
}
