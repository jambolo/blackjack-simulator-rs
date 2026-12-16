//! Chart data for average win per hand by true count.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::types::{TrueCountStats, js_number};

/// Bins with fewer hands are omitted.
pub const MIN_HANDS: u64 = 10;
/// Display range of the true-count axis.
pub const TRUE_COUNT_RANGE: (i32, i32) = (-8, 8);
/// Display range of the average-win axis.
pub const AVG_WIN_RANGE: (f64, f64) = (-0.2, 0.2);

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChartRow {
    pub true_count: i32,
    #[serde(serialize_with = "js_number")]
    pub win_rate: f64,
    pub hands: u64,
    #[serde(serialize_with = "js_number")]
    pub net_winnings: f64,
    #[serde(serialize_with = "js_number")]
    pub avg_win_per_hand: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CountSummary {
    pub true_count: i32,
    #[serde(serialize_with = "js_number")]
    pub avg_win_per_hand: f64,
    pub hands: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrueCountChart {
    /// Rows inside the display range, ascending by true count.
    pub chart_data: Vec<ChartRow>,
    /// Rows with enough hands that fall outside the display range.
    pub out_of_range_values: Vec<ChartRow>,
    /// Hands across the plotted rows.
    pub total_hands: u64,
    pub best_count: CountSummary,
    pub worst_count: CountSummary,
}

fn in_range(row: &ChartRow) -> bool {
    row.avg_win_per_hand >= AVG_WIN_RANGE.0
        && row.avg_win_per_hand <= AVG_WIN_RANGE.1
        && row.true_count >= TRUE_COUNT_RANGE.0
        && row.true_count <= TRUE_COUNT_RANGE.1
}

fn summary(row: &ChartRow) -> CountSummary {
    CountSummary {
        true_count: row.true_count,
        avg_win_per_hand: row.avg_win_per_hand,
        hands: row.hands,
    }
}

pub fn true_count_chart(true_count_stats: &BTreeMap<i32, TrueCountStats>) -> TrueCountChart {
    let all_data: Vec<ChartRow> = true_count_stats
        .iter()
        .map(|(&true_count, stats)| ChartRow {
            true_count,
            win_rate: stats.win_rate,
            hands: stats.hands,
            net_winnings: stats.net_winnings,
            avg_win_per_hand: if stats.hands > 0 {
                stats.net_winnings / stats.hands as f64
            } else {
                0.0
            },
        })
        .filter(|row| row.hands >= MIN_HANDS)
        .collect();

    let (chart_data, out_of_range_values): (Vec<ChartRow>, Vec<ChartRow>) =
        all_data.into_iter().partition(in_range);

    let mut best: Option<&ChartRow> = None;
    let mut worst: Option<&ChartRow> = None;
    for row in &chart_data {
        if best.is_none_or(|b| row.avg_win_per_hand > b.avg_win_per_hand) {
            best = Some(row);
        }
        if worst.is_none_or(|w| row.avg_win_per_hand < w.avg_win_per_hand) {
            worst = Some(row);
        }
    }

    TrueCountChart {
        total_hands: chart_data.iter().map(|row| row.hands).sum(),
        best_count: best.map(summary).unwrap_or_default(),
        worst_count: worst.map(summary).unwrap_or_default(),
        chart_data,
        out_of_range_values,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bin(hands: u64, net_winnings: f64) -> TrueCountStats {
        TrueCountStats {
            hands,
            net_winnings,
            win_rate: 50.0,
            ..TrueCountStats::default()
        }
    }

    fn row(true_count: i32, hands: u64, net_winnings: f64) -> ChartRow {
        ChartRow {
            true_count,
            win_rate: 50.0,
            hands,
            net_winnings,
            avg_win_per_hand: net_winnings / hands as f64,
        }
    }

    #[test]
    fn constants_have_expected_values() {
        assert_eq!(MIN_HANDS, 10);
        assert_eq!(TRUE_COUNT_RANGE, (-8, 8));
        assert_eq!(AVG_WIN_RANGE, (-0.2, 0.2));
    }

    #[test]
    fn empty_stats_give_an_empty_chart() {
        let chart = true_count_chart(&BTreeMap::new());
        assert_eq!(chart, TrueCountChart::default());
        assert!(chart.chart_data.is_empty());
        assert!(chart.out_of_range_values.is_empty());
        assert_eq!(chart.total_hands, 0);
        assert_eq!(
            chart.best_count,
            CountSummary {
                true_count: 0,
                avg_win_per_hand: 0.0,
                hands: 0
            }
        );
        assert_eq!(chart.worst_count, CountSummary::default());
    }

    #[test]
    fn builds_rows_ascending_by_true_count() {
        let stats = BTreeMap::from([
            (2, bin(100, 5.0)),
            (-1, bin(200, -4.0)),
            (0, bin(400, -2.0)),
        ]);
        let chart = true_count_chart(&stats);
        assert_eq!(
            chart.chart_data,
            [row(-1, 200, -4.0), row(0, 400, -2.0), row(2, 100, 5.0)]
        );
        assert!(chart.out_of_range_values.is_empty());
        assert_eq!(chart.total_hands, 700);
        assert_eq!(
            chart.best_count,
            CountSummary {
                true_count: 2,
                avg_win_per_hand: 0.05,
                hands: 100
            }
        );
        assert_eq!(
            chart.worst_count,
            CountSummary {
                true_count: -1,
                avg_win_per_hand: -0.02,
                hands: 200
            }
        );
    }

    #[test]
    fn omits_bins_with_too_few_hands() {
        let stats = BTreeMap::from([
            (0, bin(9, 9.0)),
            (1, bin(10, 1.0)),
            (20, bin(3, 3.0)),
            (2, bin(0, 0.0)),
        ]);
        let chart = true_count_chart(&stats);
        assert_eq!(chart.chart_data, [row(1, 10, 1.0)]);
        assert!(chart.out_of_range_values.is_empty());
        assert_eq!(chart.total_hands, 10);
        assert_eq!(chart.best_count, chart.worst_count);
    }

    #[test]
    fn separates_rows_outside_the_display_range() {
        let stats = BTreeMap::from([
            (-9, bin(20, 1.0)),
            (-8, bin(20, 1.0)),
            (0, bin(100, 30.0)),
            (1, bin(100, -30.0)),
            (3, bin(50, 2.0)),
            (8, bin(20, -1.0)),
            (9, bin(20, -1.0)),
        ]);
        let chart = true_count_chart(&stats);
        assert_eq!(
            chart.chart_data,
            [row(-8, 20, 1.0), row(3, 50, 2.0), row(8, 20, -1.0)]
        );
        assert_eq!(
            chart.out_of_range_values,
            [
                row(-9, 20, 1.0),
                row(0, 100, 30.0),
                row(1, 100, -30.0),
                row(9, 20, -1.0)
            ],
        );
        // Totals and extremes cover the plotted rows only
        assert_eq!(chart.total_hands, 90);
        assert_eq!(chart.best_count.true_count, -8);
        assert_eq!(chart.worst_count.true_count, 8);
    }

    #[test]
    fn range_limits_are_inclusive() {
        let stats = BTreeMap::from([(-8, bin(10, -2.0)), (8, bin(10, 2.0))]);
        let chart = true_count_chart(&stats);
        assert_eq!(chart.chart_data.len(), 2);
        assert_eq!(chart.chart_data[0].avg_win_per_hand, -0.2);
        assert_eq!(chart.chart_data[1].avg_win_per_hand, 0.2);
        assert!(chart.out_of_range_values.is_empty());
    }

    #[test]
    fn ties_keep_the_lowest_true_count() {
        let stats = BTreeMap::from([(1, bin(10, 1.0)), (2, bin(20, 2.0)), (3, bin(40, 4.0))]);
        let chart = true_count_chart(&stats);
        assert_eq!(
            chart.best_count,
            CountSummary {
                true_count: 1,
                avg_win_per_hand: 0.1,
                hands: 10
            }
        );
        assert_eq!(chart.worst_count, chart.best_count);
    }

    #[test]
    fn serializes_with_camel_case_keys_and_js_numbers() {
        let chart = true_count_chart(&BTreeMap::from([(1, bin(10, 1.0)), (9, bin(10, 20.0))]));
        assert_eq!(
            serde_json::to_string(&chart).unwrap(),
            concat!(
                r#"{"chartData":[{"trueCount":1,"winRate":50,"hands":10,"netWinnings":1,"avgWinPerHand":0.1}],"#,
                r#""outOfRangeValues":[{"trueCount":9,"winRate":50,"hands":10,"netWinnings":20,"avgWinPerHand":2}],"#,
                r#""totalHands":10,"bestCount":{"trueCount":1,"avgWinPerHand":0.1,"hands":10},"#,
                r#""worstCount":{"trueCount":1,"avgWinPerHand":0.1,"hands":10}}"#,
            ),
        );
    }
}
