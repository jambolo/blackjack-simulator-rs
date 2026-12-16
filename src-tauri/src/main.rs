//! Tauri shell — the thin adapter layer.
//!
//! This binary owns the window and exposes the compute core to the web UI as
//! a small set of commands. It contains no application logic — that lives in
//! the core crate. Keep this layer thin: translate between core types and the
//! JSON protocol the front end renders, and hand heavy work to
//! `tauri::async_runtime::spawn_blocking` so the UI never freezes.

// Hide the console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

use blackjack_simulator_rs_core::backend::Backend;
use blackjack_simulator_rs_core::error::SimulationError;
use blackjack_simulator_rs_core::export::{build_export_json, export_file_name, iso_timestamp};
use blackjack_simulator_rs_core::multi_threaded_simulator::{
    get_effective_worker_count, is_multi_threaded_supported,
};
use blackjack_simulator_rs_core::report::{SimulationReport, StrategyInfo, build_report};
use blackjack_simulator_rs_core::settings::{
    MAX_BATCH_COUNT, SHOES_PER_BATCH, load_batch_count, load_rules, load_simulation_config,
};
use blackjack_simulator_rs_core::types::{
    BlackjackRules, DECK_COUNTS, DEFAULT_RULES, DEFAULT_SIMULATION_CONFIG, SimulationConfig,
    SimulationStats, valid_penetrations,
};
use serde::Serialize;
use tauri::State;
use tauri::ipc::Channel;
use tauri_plugin_dialog::DialogExt;

// ---------------------------------------------------------------------------
// Protocol — the JSON shapes the front end consumes (mirrored in src/api.ts).
// ---------------------------------------------------------------------------

/// Everything the UI needs at start: sanitized stored settings, defaults and option lists.
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Bootstrap {
    rules: BlackjackRules,
    simulation_config: SimulationConfig,
    default_rules: BlackjackRules,
    default_simulation_config: SimulationConfig,
    /// Run size on a GPU, in batches of `shoes_per_batch` shoes.
    batch_count: u64,
    shoes_per_batch: u64,
    max_batch_count: u64,
    valid_penetrations: BTreeMap<u32, Vec<f64>>,
    multi_threaded: bool,
    /// Workers a run with the stored shoe count would use.
    worker_count: usize,
}

/// A live update of a running simulation.
#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct ProgressEvent<'a> {
    progress: f64,
    stats: &'a SimulationStats,
}

/// A failed command, shaped like a JavaScript error.
#[derive(Serialize, Clone, Debug, PartialEq)]
struct CommandError {
    name: String,
    message: String,
}

impl From<SimulationError> for CommandError {
    fn from(error: SimulationError) -> Self {
        CommandError {
            name: error.name().to_string(),
            message: error.to_string(),
        }
    }
}

impl From<String> for CommandError {
    fn from(message: String) -> Self {
        CommandError {
            name: "Error".to_string(),
            message,
        }
    }
}

/// The GPU, shared by all runs.
static BACKEND: Backend = Backend::new();

/// Abort flags of the runs in flight, by run id.
#[derive(Default)]
struct Runs(Mutex<HashMap<u32, Arc<AtomicBool>>>);

impl Runs {
    // The abort flag for a run, created on first use so a stop may arrive before the run starts.
    fn flag(&self, run_id: u32) -> Arc<AtomicBool> {
        let mut runs = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        Arc::clone(runs.entry(run_id).or_default())
    }

    fn remove(&self, run_id: u32) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&run_id);
    }
}

fn build_bootstrap(
    stored_rules: Option<&str>,
    stored_simulation_config: Option<&str>,
    stored_batch_count: Option<&str>,
) -> Bootstrap {
    let simulation_config = load_simulation_config(stored_simulation_config);
    Bootstrap {
        rules: load_rules(stored_rules),
        simulation_config,
        default_rules: DEFAULT_RULES,
        default_simulation_config: DEFAULT_SIMULATION_CONFIG,
        batch_count: load_batch_count(stored_batch_count),
        shoes_per_batch: SHOES_PER_BATCH,
        max_batch_count: MAX_BATCH_COUNT,
        valid_penetrations: DECK_COUNTS
            .into_iter()
            .map(|deck_count| (deck_count, valid_penetrations(deck_count).to_vec()))
            .collect(),
        multi_threaded: is_multi_threaded_supported(),
        worker_count: get_effective_worker_count(simulation_config.shoe_count as f64),
    }
}

// ---------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------

/// Sanitize the stored settings text and describe the available options.
#[tauri::command]
fn bootstrap(
    stored_rules: Option<String>,
    stored_simulation_config: Option<String>,
    stored_batch_count: Option<String>,
) -> Bootstrap {
    build_bootstrap(
        stored_rules.as_deref(),
        stored_simulation_config.as_deref(),
        stored_batch_count.as_deref(),
    )
}

/// Name and summary of the strategy chart the rules select.
#[tauri::command]
fn strategy_info(rules: BlackjackRules) -> Result<StrategyInfo, String> {
    blackjack_simulator_rs_core::report::strategy_info(&rules)
}

/// Round and clamp a shoe count to the allowed range.
#[tauri::command]
fn clamp_shoe_count(value: f64) -> u64 {
    blackjack_simulator_rs_core::settings::clamp_shoe_count(value)
}

/// Round and clamp a batch count to the allowed range.
#[tauri::command]
fn clamp_batch_count(value: f64) -> u64 {
    blackjack_simulator_rs_core::settings::clamp_batch_count(value)
}

/// Number of workers a run of this many shoes uses.
#[tauri::command]
fn effective_worker_count(shoe_count: f64) -> usize {
    get_effective_worker_count(shoe_count)
}

/// Name of the GPU runs use, or null if they use worker threads. The first call sets the GPU up.
#[tauri::command]
async fn gpu_name() -> Result<Option<String>, CommandError> {
    tauri::async_runtime::spawn_blocking(|| BACKEND.gpu_name())
        .await
        .map_err(|error| CommandError::from(error.to_string()))
}

/// Run a simulation on the GPU or worker threads, streaming progress, until it finishes or is stopped.
#[tauri::command]
async fn run_simulation(
    runs: State<'_, Runs>,
    run_id: u32,
    rules: BlackjackRules,
    shoe_count: f64,
    on_progress: Channel<serde_json::Value>,
) -> Result<SimulationReport, CommandError> {
    let abort = runs.flag(run_id);
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        let run = BACKEND.run_simulation(
            &rules,
            shoe_count,
            |progress, stats| {
                // A closed channel means the UI is gone; the run ends through the abort flag.
                if let Ok(event) = serde_json::to_value(ProgressEvent { progress, stats }) {
                    let _ = on_progress.send(event);
                }
            },
            &abort,
        )?;
        build_report(&rules, run).map_err(CommandError::from)
    })
    .await;
    runs.remove(run_id);
    outcome.map_err(|error| CommandError::from(error.to_string()))?
}

/// Stop a running simulation; its `run_simulation` call then fails with an `AbortError`.
#[tauri::command]
fn stop_simulation(runs: State<'_, Runs>, run_id: u32) {
    runs.flag(run_id).store(true, Ordering::Relaxed);
}

/// Ask where to save and write the export file. Returns false if the dialog was cancelled.
#[tauri::command]
async fn export_results(
    app: tauri::AppHandle,
    rules: Option<BlackjackRules>,
    simulation_config: Option<SimulationConfig>,
    results: SimulationStats,
) -> Result<bool, String> {
    let export_date = iso_timestamp(SystemTime::now());
    let json = build_export_json(
        &export_date,
        rules.as_ref(),
        simulation_config.as_ref(),
        &results,
    )?;
    let Some(target) = app
        .dialog()
        .file()
        .set_file_name(export_file_name(&export_date))
        .add_filter("JSON", &["json"])
        .blocking_save_file()
    else {
        return Ok(false);
    };
    let path = target.into_path().map_err(|error| error.to_string())?;
    std::fs::write(path, json).map_err(|error| error.to_string())?;
    Ok(true)
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(Runs::default())
        .invoke_handler(tauri::generate_handler![
            bootstrap,
            strategy_info,
            clamp_shoe_count,
            clamp_batch_count,
            effective_worker_count,
            gpu_name,
            run_simulation,
            stop_simulation,
            export_results
        ])
        .run(tauri::generate_context!())
        .expect("error while running the Tauri application");
}

// The command handlers are thin wrappers over the core crate (where the logic
// and its tests live); what is worth pinning down here is the protocol — the
// exact JSON shapes the front end deserializes (`src/api.ts` mirrors them).
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn bootstrap_serializes_to_the_wire_shape_the_frontend_expects() {
        let value = serde_json::to_value(build_bootstrap(None, None, None)).unwrap();
        assert_eq!(
            value,
            json!({
                "rules": {
                    "peekStyle": "american",
                    "deckCount": 6,
                    "penetration": 2,
                    "dealerHitsSoft17": true,
                    "doubleAfterSplit": true,
                    "resplitAces": false,
                    "hitAfterSplitAces": false,
                    "lateSurrender": false
                },
                "simulationConfig": { "shoeCount": 100000 },
                "defaultRules": {
                    "peekStyle": "american",
                    "deckCount": 6,
                    "penetration": 2,
                    "dealerHitsSoft17": true,
                    "doubleAfterSplit": true,
                    "resplitAces": false,
                    "hitAfterSplitAces": false,
                    "lateSurrender": false
                },
                "defaultSimulationConfig": { "shoeCount": 100000 },
                "batchCount": 1000,
                "shoesPerBatch": 1048576,
                "maxBatchCount": 100000,
                "validPenetrations": { "1": [0.5], "2": [0.5, 1.0], "6": [0.5, 1.0, 1.5, 2.0] },
                "multiThreaded": true,
                "workerCount": get_effective_worker_count(100_000.0)
            })
        );
    }

    #[test]
    fn bootstrap_sanitizes_stored_settings() {
        let stored = build_bootstrap(
            Some(r#"{"deckCount":2,"penetration":2,"peekStyle":"european"}"#),
            Some(r#"{"shoeCount":0}"#),
            Some("500000"),
        );
        assert_eq!(stored.rules.deck_count, 2);
        assert_eq!(stored.rules.penetration, 1.0);
        assert_eq!(
            serde_json::to_value(stored.rules.peek_style).unwrap(),
            json!("european")
        );
        assert_eq!(stored.simulation_config.shoe_count, 1);
        assert_eq!(stored.batch_count, 100_000);

        let broken = build_bootstrap(Some("not json"), Some("[]"), Some("{}"));
        assert_eq!(broken.rules, DEFAULT_RULES);
        assert_eq!(broken.simulation_config, DEFAULT_SIMULATION_CONFIG);
        assert_eq!(broken.batch_count, 1000);
    }

    #[test]
    fn progress_event_serializes_to_the_wire_shape_the_frontend_expects() {
        let stats = SimulationStats::default();
        let value = serde_json::to_value(ProgressEvent {
            progress: 42.5,
            stats: &stats,
        })
        .unwrap();
        assert_eq!(value["progress"], json!(42.5));
        assert_eq!(value["stats"]["totalHands"], json!(0));
        assert_eq!(value["stats"]["trueCountStats"], json!({}));
    }

    #[test]
    fn errors_serialize_like_javascript_errors() {
        assert_eq!(
            serde_json::to_value(CommandError::from(SimulationError::Aborted)).unwrap(),
            json!({ "name": "AbortError", "message": "Simulation aborted" })
        );
        assert_eq!(
            serde_json::to_value(CommandError::from(SimulationError::InvalidTargetShoes(0.0)))
                .unwrap(),
            json!({ "name": "RangeError", "message": "targetShoes must be a positive integer, got 0" })
        );
        assert_eq!(
            serde_json::to_value(CommandError::from(SimulationError::Worker {
                id: 2,
                message: "boom".to_string()
            }))
            .unwrap(),
            json!({ "name": "Error", "message": "Worker 2 error: boom" })
        );
    }

    #[test]
    fn a_stop_before_the_run_starts_is_kept() {
        let runs = Runs::default();
        runs.flag(7).store(true, Ordering::Relaxed);
        assert!(runs.flag(7).load(Ordering::Relaxed));
        runs.remove(7);
        assert!(!runs.flag(7).load(Ordering::Relaxed));
    }
}
