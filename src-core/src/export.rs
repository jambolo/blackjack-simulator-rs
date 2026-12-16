//! JSON export of a run.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::Serialize;

use crate::strategy_registry::get_strategy_data;
use crate::types::{BlackjackRules, SimulationConfig, SimulationStats};

pub const UNKNOWN_STRATEGY: &str = "Unknown Strategy";

/// Name of the strategy chart for the rules, or "Unknown Strategy" without rules.
pub fn strategy_name(rules: Option<&BlackjackRules>) -> Result<String, String> {
    match rules {
        Some(rules) => Ok(get_strategy_data(rules)?.name.clone()),
        None => Ok(UNKNOWN_STRATEGY.to_string()),
    }
}

// Civil date from days since the Unix epoch (proleptic Gregorian calendar).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let mp = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * mp + 2) / 5 + 1) as u32;
    let month = (if mp < 10 { mp + 3 } else { mp - 9 }) as u32;
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// UTC timestamp in ISO 8601 form with milliseconds, e.g. `2026-01-31T12:34:56.789Z`.
pub fn iso_timestamp(time: SystemTime) -> String {
    let since_epoch = time.duration_since(UNIX_EPOCH).unwrap_or(Duration::ZERO);
    let seconds = since_epoch.as_secs();
    let (year, month, day) = civil_from_days((seconds / 86_400) as i64);
    let second_of_day = seconds % 86_400;
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        second_of_day / 3_600,
        second_of_day % 3_600 / 60,
        second_of_day % 60,
        since_epoch.subsec_millis(),
    )
}

/// Default export file name for a timestamp from `iso_timestamp`.
pub fn export_file_name(export_date: &str) -> String {
    format!(
        "blackjack-simulation-{}.json",
        export_date.split('T').next().unwrap_or(export_date)
    )
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ExportData<'a> {
    export_date: &'a str,
    strategy: &'a str,
    rules: Option<&'a BlackjackRules>,
    simulation_config: Option<&'a SimulationConfig>,
    results: &'a SimulationStats,
}

/// The export document: the run's rules, shoe count, strategy name and full statistics, indented by two spaces.
pub fn build_export_json(
    export_date: &str,
    rules: Option<&BlackjackRules>,
    simulation_config: Option<&SimulationConfig>,
    results: &SimulationStats,
) -> Result<String, String> {
    let strategy = strategy_name(rules)?;
    let data = ExportData {
        export_date,
        strategy: &strategy,
        rules,
        simulation_config,
        results,
    };
    serde_json::to_string_pretty(&data).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::types::{DEFAULT_RULES, DEFAULT_SIMULATION_CONFIG, PeekStyle, TrueCountStats};

    fn at(seconds: u64, millis: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(seconds) + Duration::from_millis(millis)
    }

    fn sample_stats() -> SimulationStats {
        let bin = |hands: u64, net_winnings: f64, total_returns: f64| TrueCountStats {
            hands,
            wins: hands,
            losses: 0,
            pushes: 0,
            blackjacks: 0,
            net_winnings,
            win_rate: 100.0,
            bet_amount: 0.5,
            total_returns,
        };
        SimulationStats {
            total_hands: 8,
            total_shoes: 1,
            wins: 5,
            losses: 3,
            pushes: 1,
            blackjacks: 1,
            surrenders: 0,
            doubles: 2,
            splits: 1,
            net_winnings: 3.0,
            sum_squared_net_win: 14.5,
            true_count_frequency: BTreeMap::from([(-1, 3), (0, 5)]),
            true_count_stats: BTreeMap::from([(-1, bin(3, 1.5, 0.75)), (0, bin(5, 1.5, 0.75))]),
            win_rate: 62.5,
            house_edge: -37.5,
            standard_deviation: 1.25,
            house_edge_standard_error: 44.0,
        }
    }

    #[test]
    fn formats_known_instants() {
        assert_eq!(iso_timestamp(UNIX_EPOCH), "1970-01-01T00:00:00.000Z");
        assert_eq!(iso_timestamp(at(0, 1)), "1970-01-01T00:00:00.001Z");
        assert_eq!(iso_timestamp(at(86_399, 999)), "1970-01-01T23:59:59.999Z");
        assert_eq!(iso_timestamp(at(86_400, 0)), "1970-01-02T00:00:00.000Z");
        assert_eq!(
            iso_timestamp(at(1_000_000_000, 0)),
            "2001-09-09T01:46:40.000Z"
        );
        assert_eq!(
            iso_timestamp(at(1_798_761_599, 999)),
            "2026-12-31T23:59:59.999Z"
        );
        assert_eq!(
            iso_timestamp(at(1_798_761_600, 0)),
            "2027-01-01T00:00:00.000Z"
        );
    }

    #[test]
    fn formats_leap_days() {
        assert_eq!(
            iso_timestamp(at(1_709_210_096, 789)),
            "2024-02-29T12:34:56.789Z"
        );
        assert_eq!(
            iso_timestamp(at(1_709_251_200, 0)),
            "2024-03-01T00:00:00.000Z"
        );
        assert_eq!(
            iso_timestamp(at(951_868_799, 0)),
            "2000-02-29T23:59:59.000Z"
        );
        // 2100 is not a leap year
        assert_eq!(
            iso_timestamp(at(4_107_542_399, 0)),
            "2100-02-28T23:59:59.000Z"
        );
        assert_eq!(
            iso_timestamp(at(4_107_542_400, 0)),
            "2100-03-01T00:00:00.000Z"
        );
    }

    #[test]
    fn instants_before_the_epoch_clamp_to_it() {
        assert_eq!(
            iso_timestamp(UNIX_EPOCH - Duration::from_secs(1)),
            "1970-01-01T00:00:00.000Z"
        );
    }

    #[test]
    fn names_the_export_file_after_the_date() {
        assert_eq!(
            export_file_name("2024-02-29T12:34:56.789Z"),
            "blackjack-simulation-2024-02-29.json"
        );
        assert_eq!(
            export_file_name(&iso_timestamp(UNIX_EPOCH)),
            "blackjack-simulation-1970-01-01.json"
        );
        assert_eq!(
            export_file_name("2026-12-31"),
            "blackjack-simulation-2026-12-31.json"
        );
    }

    #[test]
    fn names_the_strategy() {
        assert_eq!(UNKNOWN_STRATEGY, "Unknown Strategy");
        assert_eq!(strategy_name(None), Ok("Unknown Strategy".to_string()));
        assert_eq!(
            strategy_name(Some(&DEFAULT_RULES)),
            Ok("Basic Strategy - 4-8 decks, H17, DAS, NS".to_string())
        );
        let uncovered = BlackjackRules {
            deck_count: 3,
            ..DEFAULT_RULES
        };
        assert!(
            strategy_name(Some(&uncovered))
                .unwrap_err()
                .contains("No strategy chart for")
        );
    }

    #[test]
    fn builds_the_export_document() {
        let rules = BlackjackRules {
            peek_style: PeekStyle::European,
            penetration: 1.5,
            ..DEFAULT_RULES
        };
        let config = SimulationConfig { shoe_count: 1 };
        let json = build_export_json(
            "2024-02-29T12:34:56.789Z",
            Some(&rules),
            Some(&config),
            &sample_stats(),
        )
        .unwrap();
        let expected = r#"{
  "exportDate": "2024-02-29T12:34:56.789Z",
  "strategy": "Basic Strategy - 4-8 decks, H17, DAS, NS, ENHC",
  "rules": {
    "peekStyle": "european",
    "deckCount": 6,
    "penetration": 1.5,
    "dealerHitsSoft17": true,
    "doubleAfterSplit": true,
    "resplitAces": false,
    "hitAfterSplitAces": false,
    "lateSurrender": false
  },
  "simulationConfig": {
    "shoeCount": 1
  },
  "results": {
    "totalHands": 8,
    "totalShoes": 1,
    "wins": 5,
    "losses": 3,
    "pushes": 1,
    "blackjacks": 1,
    "surrenders": 0,
    "doubles": 2,
    "splits": 1,
    "netWinnings": 3,
    "sumSquaredNetWin": 14.5,
    "trueCountFrequency": {
      "0": 5,
      "-1": 3
    },
    "trueCountStats": {
      "0": {
        "hands": 5,
        "wins": 5,
        "losses": 0,
        "pushes": 0,
        "blackjacks": 0,
        "netWinnings": 1.5,
        "winRate": 100,
        "betAmount": 0.5,
        "totalReturns": 0.75
      },
      "-1": {
        "hands": 3,
        "wins": 3,
        "losses": 0,
        "pushes": 0,
        "blackjacks": 0,
        "netWinnings": 1.5,
        "winRate": 100,
        "betAmount": 0.5,
        "totalReturns": 0.75
      }
    },
    "winRate": 62.5,
    "houseEdge": -37.5,
    "standardDeviation": 1.25,
    "houseEdgeStandardError": 44
  }
}"#;
        assert_eq!(json, expected);
    }

    #[test]
    fn exports_whole_floats_without_a_fraction() {
        let json = build_export_json(
            "d",
            Some(&DEFAULT_RULES),
            Some(&DEFAULT_SIMULATION_CONFIG),
            &sample_stats(),
        )
        .unwrap();
        assert!(json.contains("\"penetration\": 2,\n"), "{json}");
        assert!(json.contains("\"netWinnings\": 3,\n"), "{json}");
        assert!(json.contains("\"houseEdgeStandardError\": 44\n"), "{json}");
        assert!(json.contains("\"shoeCount\": 100000\n"), "{json}");
        assert!(!json.contains(".0"), "{json}");
    }

    #[test]
    fn exports_without_rules_or_config() {
        let json = build_export_json(
            "2026-01-31T00:00:00.000Z",
            None,
            None,
            &SimulationStats::default(),
        )
        .unwrap();
        assert!(json.starts_with(concat!(
            "{\n  \"exportDate\": \"2026-01-31T00:00:00.000Z\",\n  \"strategy\": \"Unknown Strategy\",\n",
            "  \"rules\": null,\n  \"simulationConfig\": null,\n  \"results\": {\n    \"totalHands\": 0,\n",
        )));
        assert!(
            json.contains("\"trueCountFrequency\": {},\n    \"trueCountStats\": {},\n"),
            "{json}"
        );
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(value["results"]["houseEdge"], serde_json::json!(0));
    }

    #[test]
    fn export_fails_without_a_matching_chart() {
        let uncovered = BlackjackRules {
            deck_count: 3,
            ..DEFAULT_RULES
        };
        let error = build_export_json("d", Some(&uncovered), None, &SimulationStats::default())
            .unwrap_err();
        assert!(error.contains("No strategy chart for"), "{error}");
    }
}
