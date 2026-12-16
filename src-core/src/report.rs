//! What the UI shows for a finished run.

use serde::Serialize;

use crate::backend::Run;
use crate::betting::{BettingSummary, summarize_betting_returns};
use crate::strategy_registry::get_strategy_data;
use crate::true_count_chart::{TrueCountChart, true_count_chart};
use crate::types::{BlackjackRules, SimulationStats};

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StrategyInfo {
    pub name: String,
    pub summary: String,
}

/// Name and rules summary of the chart selected for the rules.
pub fn strategy_info(rules: &BlackjackRules) -> Result<StrategyInfo, String> {
    let data = get_strategy_data(rules)?;
    Ok(StrategyInfo {
        name: data.name.clone(),
        summary: data.summary.clone(),
    })
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SimulationReport {
    pub stats: SimulationStats,
    pub strategy_name: String,
    pub betting_summary: BettingSummary,
    pub true_count_chart: TrueCountChart,
    /// The GPU that played the run, or `None` if it ran on CPU threads.
    pub gpu_name: Option<String>,
}

/// Final statistics with the strategy name, betting-returns table and true-count chart data.
pub fn build_report(rules: &BlackjackRules, run: Run) -> Result<SimulationReport, String> {
    let Run { stats, gpu_name } = run;
    Ok(SimulationReport {
        strategy_name: get_strategy_data(rules)?.name.clone(),
        betting_summary: summarize_betting_returns(&stats.true_count_stats),
        true_count_chart: true_count_chart(&stats.true_count_stats),
        stats,
        gpu_name,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::create_seeded_rng;
    use crate::simulator::{BlackjackGame, play_shoes};
    use crate::types::{DEFAULT_RULES, PeekStyle};

    fn seeded_stats() -> SimulationStats {
        let mut game = BlackjackGame::with_rng(DEFAULT_RULES, create_seeded_rng(3)).unwrap();
        play_shoes(&mut game, 20, |_, _| {});
        game.stats()
    }

    fn cpu_run(stats: SimulationStats) -> Run {
        Run {
            stats,
            gpu_name: None,
        }
    }

    #[test]
    fn strategy_info_names_the_selected_chart() {
        assert_eq!(
            strategy_info(&DEFAULT_RULES),
            Ok(StrategyInfo {
                name: "Basic Strategy - 4-8 decks, H17, DAS, NS".to_string(),
                summary: "4-8 decks, H17, DAS, NS".to_string(),
            }),
        );
        let rules = BlackjackRules {
            peek_style: PeekStyle::European,
            deck_count: 1,
            dealer_hits_soft17: false,
            double_after_split: false,
            late_surrender: true,
            ..DEFAULT_RULES
        };
        let info = strategy_info(&rules).unwrap();
        assert_eq!(info.summary, "1 deck, S17, NDAS, LS, ENHC");
        assert_eq!(info.name, "Basic Strategy - 1 deck, S17, NDAS, LS, ENHC");
        assert_eq!(
            serde_json::to_string(&info).unwrap(),
            r#"{"name":"Basic Strategy - 1 deck, S17, NDAS, LS, ENHC","summary":"1 deck, S17, NDAS, LS, ENHC"}"#,
        );
    }

    #[test]
    fn strategy_info_fails_without_a_matching_chart() {
        let error = strategy_info(&BlackjackRules {
            deck_count: 3,
            ..DEFAULT_RULES
        })
        .unwrap_err();
        assert!(error.contains("No strategy chart for"), "{error}");
    }

    #[test]
    fn report_combines_stats_strategy_betting_and_chart() {
        let stats = seeded_stats();
        let report = build_report(&DEFAULT_RULES, cpu_run(stats.clone())).unwrap();
        assert_eq!(
            report.strategy_name,
            "Basic Strategy - 4-8 decks, H17, DAS, NS"
        );
        assert_eq!(
            report.betting_summary,
            summarize_betting_returns(&stats.true_count_stats)
        );
        assert_eq!(
            report.true_count_chart,
            true_count_chart(&stats.true_count_stats)
        );
        assert_eq!(report.betting_summary.total_rounds, stats.total_hands);
        assert!(!report.true_count_chart.chart_data.is_empty());
        assert_eq!(report.stats, stats);
    }

    #[test]
    fn report_of_empty_stats_is_empty() {
        let report = build_report(&DEFAULT_RULES, cpu_run(SimulationStats::default())).unwrap();
        assert_eq!(report.stats, SimulationStats::default());
        assert_eq!(report.betting_summary, BettingSummary::default());
        assert_eq!(report.true_count_chart, TrueCountChart::default());
    }

    #[test]
    fn report_fails_without_a_matching_chart() {
        let rules = BlackjackRules {
            deck_count: 3,
            ..DEFAULT_RULES
        };
        let error = build_report(&rules, cpu_run(SimulationStats::default())).unwrap_err();
        assert!(error.contains("No strategy chart for"), "{error}");
    }

    #[test]
    fn report_serializes_with_camel_case_keys() {
        let run = Run {
            stats: seeded_stats(),
            gpu_name: Some("Test GPU".to_string()),
        };
        let report = build_report(&DEFAULT_RULES, run).unwrap();
        let value = serde_json::to_value(&report).unwrap();
        let keys: Vec<&str> = value
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(keys.len(), 5);
        for key in [
            "stats",
            "strategyName",
            "bettingSummary",
            "trueCountChart",
            "gpuName",
        ] {
            assert!(keys.contains(&key), "{key}");
        }
        assert_eq!(value["gpuName"], serde_json::json!("Test GPU"));
        assert_eq!(value["stats"]["totalShoes"], serde_json::json!(20));
        assert!(value["bettingSummary"]["avgReturnPerRound"].is_number());
        assert!(value["trueCountChart"]["bestCount"]["avgWinPerHand"].is_number());
        let text = serde_json::to_string(&report).unwrap();
        assert!(text.starts_with(r#"{"stats":{"totalHands":"#), "{text}");
    }
}
