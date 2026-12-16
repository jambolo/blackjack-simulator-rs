//! Times a simulation on every GPU and graphics API of this machine and on the CPU threads.
//! Usage: gpu [shoes] [rules JSON]

use std::sync::atomic::AtomicBool;
use std::time::Instant;

use blackjack_simulator_rs_core::gpu_simulator::GpuSimulator;
use blackjack_simulator_rs_core::multi_threaded_simulator::run_simulation_multi_threaded;
use blackjack_simulator_rs_core::types::{BlackjackRules, DEFAULT_RULES, SimulationStats};

fn report(name: &str, started: Instant, stats: &SimulationStats) {
    let seconds = started.elapsed().as_secs_f64();
    println!(
        "{name}: {seconds:.3} s, {:.0} hands/s, house edge {:.4}% ± {:.4}%",
        stats.total_hands as f64 / seconds,
        stats.house_edge,
        stats.house_edge_standard_error
    );
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    let shoes: f64 = args
        .get(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(100_000.0);
    let rules: BlackjackRules = match args.get(2) {
        Some(json) => serde_json::from_str(json).map_err(|error| error.to_string())?,
        None => DEFAULT_RULES,
    };
    let abort = AtomicBool::new(false);

    for simulator in GpuSimulator::all() {
        let simulator = match simulator {
            Ok(simulator) => simulator,
            Err(error) => {
                println!("{error}");
                continue;
            }
        };
        let name = format!("{} ({})", simulator.name(), simulator.api());
        let started = Instant::now();
        match simulator.run_simulation(&rules, shoes, 1, |_, _| {}, &abort) {
            Ok(stats) => report(&name, started, &stats),
            Err(error) => println!("{name}: {error}"),
        }
    }

    let started = Instant::now();
    let stats = run_simulation_multi_threaded(&rules, shoes, |_, _| {}, &abort)
        .map_err(|error| error.to_string())?;
    report("CPU threads", started, &stats);
    Ok(())
}
