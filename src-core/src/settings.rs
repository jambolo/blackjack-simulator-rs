//! Sanitizing of stored settings.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::types::{
    BlackjackRules, DEFAULT_RULES, DEFAULT_SIMULATION_CONFIG, PEEK_STYLES, SimulationConfig,
    valid_penetrations,
};

pub const RULES_STORAGE_KEY: &str = "blackjack-rules";
pub const SIMULATION_CONFIG_STORAGE_KEY: &str = "simulation-config";
pub const MIN_SHOE_COUNT: u64 = 1;
pub const MAX_SHOE_COUNT: u64 = 100_000_000;
pub const BATCH_COUNT_STORAGE_KEY: &str = "batch-count";
/// Runs on a GPU are sized in batches of this many shoes.
pub const SHOES_PER_BATCH: u64 = 1_048_576;
pub const DEFAULT_BATCH_COUNT: u64 = 1000;
pub const MAX_BATCH_COUNT: u64 = 100_000;

/// The settings a run was started with.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunSettings {
    pub rules: BlackjackRules,
    pub simulation_config: SimulationConfig,
}

// Rounds to the nearest whole number within min..=max; the default when not finite.
fn clamp_count(value: f64, min: u64, max: u64, default: u64) -> u64 {
    if !value.is_finite() {
        return default;
    }
    // Round half up, like Math.round
    let rounded = (value + 0.5).floor();
    rounded.clamp(min as f64, max as f64) as u64
}

/// Rounds to the nearest whole shoe count within 1..=100,000,000; the default when not finite.
pub fn clamp_shoe_count(value: f64) -> u64 {
    clamp_count(
        value,
        MIN_SHOE_COUNT,
        MAX_SHOE_COUNT,
        DEFAULT_SIMULATION_CONFIG.shoe_count,
    )
}

/// Rounds to the nearest whole batch count within 1..=100000; the default when not finite.
pub fn clamp_batch_count(value: f64) -> u64 {
    clamp_count(value, 1, MAX_BATCH_COUNT, DEFAULT_BATCH_COUNT)
}

/// Keeps each stored rule whose type and value are valid and fills the rest from the defaults.
pub fn sanitize_rules(value: &Value) -> BlackjackRules {
    let Some(object) = value.as_object() else {
        return DEFAULT_RULES;
    };
    let flag =
        |key: &str, default: bool| object.get(key).and_then(Value::as_bool).unwrap_or(default);

    let deck_count = match object.get("deckCount").and_then(Value::as_f64) {
        Some(1.0) => 1,
        Some(2.0) => 2,
        Some(6.0) => 6,
        _ => DEFAULT_RULES.deck_count,
    };
    let allowed = valid_penetrations(deck_count);
    let penetration = object
        .get("penetration")
        .and_then(Value::as_f64)
        .filter(|penetration| allowed.contains(penetration))
        .unwrap_or(allowed[allowed.len() - 1]);
    let peek_style = object
        .get("peekStyle")
        .and_then(Value::as_str)
        .and_then(|name| PEEK_STYLES.into_iter().find(|style| style.as_str() == name))
        .unwrap_or(DEFAULT_RULES.peek_style);

    BlackjackRules {
        peek_style,
        deck_count,
        penetration,
        dealer_hits_soft17: flag("dealerHitsSoft17", DEFAULT_RULES.dealer_hits_soft17),
        double_after_split: flag("doubleAfterSplit", DEFAULT_RULES.double_after_split),
        resplit_aces: flag("resplitAces", DEFAULT_RULES.resplit_aces),
        hit_after_split_aces: flag("hitAfterSplitAces", DEFAULT_RULES.hit_after_split_aces),
        late_surrender: flag("lateSurrender", DEFAULT_RULES.late_surrender),
    }
}

pub fn sanitize_simulation_config(value: &Value) -> SimulationConfig {
    let Some(object) = value.as_object() else {
        return DEFAULT_SIMULATION_CONFIG;
    };
    SimulationConfig {
        shoe_count: object
            .get("shoeCount")
            .and_then(Value::as_f64)
            .map_or(DEFAULT_SIMULATION_CONFIG.shoe_count, clamp_shoe_count),
    }
}

/// Reads stored rules text: the defaults when absent or not JSON, sanitized otherwise.
pub fn load_rules(stored: Option<&str>) -> BlackjackRules {
    stored
        .and_then(|text| serde_json::from_str::<Value>(text).ok())
        .map_or(DEFAULT_RULES, |value| sanitize_rules(&value))
}

/// Reads stored simulation config text: the defaults when absent or not JSON, sanitized otherwise.
pub fn load_simulation_config(stored: Option<&str>) -> SimulationConfig {
    stored
        .and_then(|text| serde_json::from_str::<Value>(text).ok())
        .map_or(DEFAULT_SIMULATION_CONFIG, |value| {
            sanitize_simulation_config(&value)
        })
}

/// Reads a stored batch count: the default when absent or not a number, clamped otherwise.
pub fn load_batch_count(stored: Option<&str>) -> u64 {
    stored
        .and_then(|text| serde_json::from_str::<f64>(text).ok())
        .map_or(DEFAULT_BATCH_COUNT, clamp_batch_count)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn keys(value: &Value) -> Vec<String> {
        let mut keys: Vec<String> = value.as_object().unwrap().keys().cloned().collect();
        keys.sort();
        keys
    }

    #[test]
    fn constants_have_expected_values() {
        assert_eq!(RULES_STORAGE_KEY, "blackjack-rules");
        assert_eq!(SIMULATION_CONFIG_STORAGE_KEY, "simulation-config");
        assert_eq!(MIN_SHOE_COUNT, 1);
        assert_eq!(MAX_SHOE_COUNT, 100_000_000);
        assert_eq!(BATCH_COUNT_STORAGE_KEY, "batch-count");
        assert_eq!(SHOES_PER_BATCH, 1_048_576);
        assert_eq!(DEFAULT_BATCH_COUNT, 1000);
        assert_eq!(MAX_BATCH_COUNT, 100_000);
    }

    #[test]
    fn clamp_shoe_count_clamps_and_rounds() {
        assert_eq!(clamp_shoe_count(0.0), 1);
        assert_eq!(clamp_shoe_count(-5.0), 1);
        assert_eq!(clamp_shoe_count(2.6), 3);
        assert_eq!(clamp_shoe_count(0.4), 1);
        assert_eq!(clamp_shoe_count(200_000_000.0), 100_000_000);
        assert_eq!(clamp_shoe_count(f64::NAN), 100_000);
        assert_eq!(clamp_shoe_count(f64::INFINITY), 100_000);
        assert_eq!(clamp_shoe_count(f64::NEG_INFINITY), 100_000);
        // Halves round up, like Math.round
        assert_eq!(clamp_shoe_count(2.5), 3);
        assert_eq!(clamp_shoe_count(3.5), 4);
    }

    #[test]
    fn clamp_batch_count_clamps_and_rounds() {
        assert_eq!(clamp_batch_count(0.0), 1);
        assert_eq!(clamp_batch_count(-5.0), 1);
        assert_eq!(clamp_batch_count(2.5), 3);
        assert_eq!(clamp_batch_count(100_000.0), 100_000);
        assert_eq!(clamp_batch_count(100_001.0), 100_000);
        assert_eq!(clamp_batch_count(f64::NAN), 1000);
    }

    #[test]
    fn load_batch_count_reads_stored_text() {
        assert_eq!(load_batch_count(None), 1000);
        assert_eq!(load_batch_count(Some("not json")), 1000);
        assert_eq!(load_batch_count(Some(r#""5""#)), 1000);
        assert_eq!(load_batch_count(Some("5")), 5);
        assert_eq!(load_batch_count(Some("0")), 1);
        assert_eq!(load_batch_count(Some("500000")), 100_000);
    }

    #[test]
    fn sanitize_rules_returns_defaults_for_bad_input() {
        assert_eq!(sanitize_rules(&json!(null)), DEFAULT_RULES);
        assert_eq!(sanitize_rules(&json!("x")), DEFAULT_RULES);
        assert_eq!(sanitize_rules(&json!([])), DEFAULT_RULES);
        assert_eq!(sanitize_rules(&json!({})), DEFAULT_RULES);
    }

    #[test]
    fn sanitize_rules_fixes_penetration_for_deck_count() {
        let r = sanitize_rules(&json!({ "deckCount": 1, "penetration": 2 }));
        assert_eq!(r.deck_count, 1);
        assert_eq!(r.penetration, 0.5);
    }

    #[test]
    fn sanitize_rules_fixes_invalid_deck_count() {
        assert_eq!(sanitize_rules(&json!({ "deckCount": 3 })).deck_count, 6);
    }

    #[test]
    fn sanitize_rules_fixes_wrong_types() {
        assert!(!sanitize_rules(&json!({ "lateSurrender": "yes" })).late_surrender);
    }

    #[test]
    fn sanitize_rules_drops_unknown_keys() {
        let r = sanitize_rules(&json!({ "lateSurrender": true, "extra": 1 }));
        assert!(r.late_surrender);
        assert!(serde_json::to_value(r).unwrap().get("extra").is_none());
    }

    #[test]
    fn sanitize_rules_has_exact_keys_and_keeps_valid_rules() {
        let r = serde_json::to_value(sanitize_rules(&json!({}))).unwrap();
        let defaults = serde_json::to_value(DEFAULT_RULES).unwrap();
        assert_eq!(keys(&r), keys(&defaults));
        assert_eq!(sanitize_rules(&defaults), DEFAULT_RULES);
    }

    #[test]
    fn sanitize_rules_keeps_every_valid_stored_value() {
        let stored = json!({
            "peekStyle": "european",
            "deckCount": 2,
            "penetration": 1,
            "dealerHitsSoft17": false,
            "doubleAfterSplit": false,
            "resplitAces": true,
            "hitAfterSplitAces": true,
            "lateSurrender": true,
        });
        let expected = BlackjackRules {
            peek_style: crate::types::PeekStyle::European,
            deck_count: 2,
            penetration: 1.0,
            dealer_hits_soft17: false,
            double_after_split: false,
            resplit_aces: true,
            hit_after_split_aces: true,
            late_surrender: true,
        };
        assert_eq!(sanitize_rules(&stored), expected);
        assert_eq!(
            sanitize_rules(&json!({ "peekStyle": "asian" })).peek_style,
            DEFAULT_RULES.peek_style
        );
        // An invalid penetration falls back to the deepest one for the deck count
        assert_eq!(
            sanitize_rules(&json!({ "deckCount": 2, "penetration": 1.5 })).penetration,
            1.0
        );
        assert_eq!(
            sanitize_rules(&json!({ "penetration": "1" })).penetration,
            2.0
        );
    }

    #[test]
    fn sanitize_simulation_config_sanitizes() {
        assert_eq!(
            sanitize_simulation_config(&json!({})),
            SimulationConfig {
                shoe_count: 100_000
            }
        );
        assert_eq!(
            sanitize_simulation_config(&json!({ "shoeCount": 0 })).shoe_count,
            1
        );
        assert_eq!(
            sanitize_simulation_config(&json!({ "shoeCount": 5000.4 })).shoe_count,
            5000
        );
        assert_eq!(
            sanitize_simulation_config(&json!({ "shoeCount": "5000" })).shoe_count,
            100_000
        );
        assert_eq!(
            sanitize_simulation_config(&json!({ "shoeCount": 1e12 })).shoe_count,
            100_000_000
        );
        assert_eq!(
            sanitize_simulation_config(&json!(null)),
            SimulationConfig {
                shoe_count: 100_000
            }
        );
    }

    #[test]
    fn load_rules_reads_stored_text() {
        assert_eq!(load_rules(None), DEFAULT_RULES);
        assert_eq!(load_rules(Some("not json")), DEFAULT_RULES);
        assert_eq!(load_rules(Some("")), DEFAULT_RULES);
        let loaded = load_rules(Some(
            r#"{"deckCount":1,"penetration":2,"lateSurrender":true}"#,
        ));
        assert_eq!(
            loaded,
            BlackjackRules {
                deck_count: 1,
                penetration: 0.5,
                late_surrender: true,
                ..DEFAULT_RULES
            }
        );
        let stored = serde_json::to_string(&loaded).unwrap();
        assert_eq!(load_rules(Some(&stored)), loaded);
    }

    #[test]
    fn load_simulation_config_reads_stored_text() {
        assert_eq!(load_simulation_config(None), DEFAULT_SIMULATION_CONFIG);
        assert_eq!(load_simulation_config(Some("{")), DEFAULT_SIMULATION_CONFIG);
        assert_eq!(
            load_simulation_config(Some(r#"{"shoeCount":2500}"#)).shoe_count,
            2500
        );
        assert_eq!(
            load_simulation_config(Some(r#"{"shoeCount":-1}"#)).shoe_count,
            1
        );
    }

    #[test]
    fn run_settings_serialize_with_camel_case_keys() {
        let settings = RunSettings {
            rules: DEFAULT_RULES,
            simulation_config: DEFAULT_SIMULATION_CONFIG,
        };
        let value = serde_json::to_value(settings).unwrap();
        assert_eq!(keys(&value), ["rules", "simulationConfig"]);
        assert_eq!(
            serde_json::from_value::<RunSettings>(value).unwrap(),
            settings
        );
    }
}
