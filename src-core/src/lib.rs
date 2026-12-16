//! Compute core — all non-UI logic lives here.
//!
//! This crate knows nothing about Tauri, the webview, or any UI. That
//! separation is deliberate: it lets the logic be unit-tested, benchmarked,
//! or reused headless without a GUI. Grow the application by adding logic
//! (and its tests) here, then exposing it through a thin command in the
//! `src-tauri` shell.

pub mod backend;
pub mod betting;
pub mod blackjack_engine;
pub mod card_counter;
pub mod dealer_logic;
pub mod error;
pub mod export;
pub mod gpu_simulator;
pub mod multi_threaded_simulator;
pub mod player_logic;
pub mod report;
pub mod rng;
pub mod settings;
pub mod simulator;
pub mod strategy_loader;
pub mod strategy_registry;
pub mod true_count_chart;
pub mod types;
