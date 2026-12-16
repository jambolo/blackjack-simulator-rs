//! Chooses where a run executes: on the GPU, or on CPU threads when there is no usable GPU.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, PoisonError};

use crate::error::SimulationError;
use crate::gpu_simulator::GpuSimulator;
use crate::multi_threaded_simulator::{panic_message, run_simulation_multi_threaded};
use crate::types::{BlackjackRules, SimulationStats};

enum Gpu {
    /// Not looked for yet.
    Unknown,
    Ready(Arc<GpuSimulator>),
    /// There is none, or it failed.
    Unavailable,
}

/// The GPU, set up on first use and kept for later runs.
pub struct Backend {
    gpu: Mutex<Gpu>,
}

/// A finished run.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub stats: SimulationStats,
    /// The GPU that played it, or `None` if it ran on CPU threads.
    pub gpu_name: Option<String>,
}

impl Default for Backend {
    fn default() -> Self {
        Backend::new()
    }
}

impl Backend {
    pub const fn new() -> Self {
        Backend {
            gpu: Mutex::new(Gpu::Unknown),
        }
    }

    // Looking for a GPU can take a second; callers arriving meanwhile wait for the result.
    fn gpu(&self) -> Option<Arc<GpuSimulator>> {
        let mut gpu = self.gpu.lock().unwrap_or_else(PoisonError::into_inner);
        if matches!(*gpu, Gpu::Unknown) {
            *gpu = match catch_unwind(GpuSimulator::new) {
                Ok(Some(simulator)) => Gpu::Ready(Arc::new(simulator)),
                _ => Gpu::Unavailable,
            };
        }
        match &*gpu {
            Gpu::Ready(simulator) => Some(Arc::clone(simulator)),
            _ => None,
        }
    }

    /// Name of the GPU the next run uses, or `None` if it will use CPU threads.
    pub fn gpu_name(&self) -> Option<String> {
        self.gpu().map(|simulator| simulator.name().to_string())
    }

    /// Plays exactly `target_shoes` shoes, reporting live stats through `on_progress` (100 with the
    /// final stats last). A GPU failure fails the run, and later runs use CPU threads.
    pub fn run_simulation(
        &self,
        rules: &BlackjackRules,
        target_shoes: f64,
        on_progress: impl FnMut(f64, &SimulationStats),
        abort: &AtomicBool,
    ) -> Result<Run, SimulationError> {
        let Some(simulator) = self.gpu() else {
            let stats = run_simulation_multi_threaded(rules, target_shoes, on_progress, abort)?;
            return Ok(Run {
                stats,
                gpu_name: None,
            });
        };

        let seed = fastrand::u64(..);
        let result = catch_unwind(AssertUnwindSafe(|| {
            simulator.run_simulation(rules, target_shoes, seed, on_progress, abort)
        }))
        .unwrap_or_else(|payload| Err(SimulationError::Gpu(panic_message(payload))));
        if matches!(result, Err(SimulationError::Gpu(_))) {
            *self.gpu.lock().unwrap_or_else(PoisonError::into_inner) = Gpu::Unavailable;
        }
        Ok(Run {
            stats: result?,
            gpu_name: Some(simulator.name().to_string()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::DEFAULT_RULES;

    fn run(backend: &Backend, shoes: f64) -> (Result<Run, SimulationError>, Vec<f64>) {
        let mut reports = Vec::new();
        let result = backend.run_simulation(
            &DEFAULT_RULES,
            shoes,
            |progress, _| reports.push(progress),
            &AtomicBool::new(false),
        );
        (result, reports)
    }

    fn with_gpu(gpu: Gpu) -> Backend {
        Backend {
            gpu: Mutex::new(gpu),
        }
    }

    // Any adapter will do, software renderers included.
    fn any_simulator() -> Option<Arc<GpuSimulator>> {
        GpuSimulator::all()
            .into_iter()
            .find_map(Result::ok)
            .map(Arc::new)
    }

    #[test]
    fn a_run_uses_the_gpu_it_names() {
        let backend = Backend::new();
        let name = backend.gpu_name();
        let (result, reports) = run(&backend, 10.0);
        let run = result.unwrap();
        assert_eq!(run.gpu_name, name);
        assert_eq!(run.stats.total_shoes, 10);
        assert_eq!(reports.last(), Some(&100.0));
    }

    #[test]
    fn runs_on_cpu_threads_without_a_gpu() {
        let backend = with_gpu(Gpu::Unavailable);
        assert_eq!(backend.gpu_name(), None);
        let run = run(&backend, 10.0).0.unwrap();
        assert_eq!(run.gpu_name, None);
        assert_eq!(run.stats.total_shoes, 10);
    }

    #[test]
    fn later_runs_use_cpu_threads_after_a_gpu_failure() {
        let Some(simulator) = any_simulator() else {
            return;
        };
        simulator.fail("boom");
        let backend = with_gpu(Gpu::Ready(simulator));
        let (result, _) = run(&backend, 10.0);
        assert_eq!(result, Err(SimulationError::Gpu("boom".to_string())));
        assert_eq!(backend.gpu_name(), None);
        assert_eq!(run(&backend, 10.0).0.unwrap().stats.total_shoes, 10);
    }

    #[test]
    fn a_panic_on_the_gpu_path_is_a_gpu_failure() {
        let Some(simulator) = any_simulator() else {
            return;
        };
        let backend = with_gpu(Gpu::Ready(simulator));
        let result = backend.run_simulation(
            &DEFAULT_RULES,
            1.0,
            |_, _| panic!("boom"),
            &AtomicBool::new(false),
        );
        assert_eq!(result, Err(SimulationError::Gpu("boom".to_string())));
        assert_eq!(backend.gpu_name(), None);
    }

    #[test]
    fn bad_input_and_stops_keep_the_gpu() {
        let Some(simulator) = any_simulator() else {
            return;
        };
        let backend = with_gpu(Gpu::Ready(simulator));
        let (result, _) = run(&backend, 0.0);
        assert_eq!(result, Err(SimulationError::InvalidTargetShoes(0.0)));
        let result = backend.run_simulation(&DEFAULT_RULES, 1.0, |_, _| {}, &AtomicBool::new(true));
        assert_eq!(result, Err(SimulationError::Aborted));
        assert!(backend.gpu_name().is_some());
    }
}
