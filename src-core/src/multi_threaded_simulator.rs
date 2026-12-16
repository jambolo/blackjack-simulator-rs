//! Worker pool and stats merging.

use std::any::Any;
use std::collections::BTreeMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use crate::error::SimulationError;
use crate::simulator::{BlackjackGame, finalize_stats};
use crate::types::{
    BlackjackRules, PartialStats, SimulationStats, SimulationTask, TrueCountStats, WorkerMessage,
};

/// Most workers a run uses.
pub const MAX_WORKERS: usize = 8;

fn hardware_concurrency() -> usize {
    thread::available_parallelism().map_or(4, |n| n.get())
}

/// Workers used when the shoe count does not limit them.
pub fn default_worker_count() -> usize {
    hardware_concurrency().clamp(1, MAX_WORKERS)
}

/// Threads are always available natively.
pub fn is_multi_threaded_supported() -> bool {
    true
}

/// The shoe count as an integer, if it is one and at least 1.
pub fn validate_target_shoes(target_shoes: f64) -> Result<u64, SimulationError> {
    if target_shoes.is_finite()
        && target_shoes.fract() == 0.0
        && target_shoes >= 1.0
        && target_shoes < u64::MAX as f64
    {
        Ok(target_shoes as u64)
    } else {
        Err(SimulationError::InvalidTargetShoes(target_shoes))
    }
}

/// Number of workers a run of `target_shoes` uses: min(hardware concurrency, 8, shoes), at least 1.
pub fn get_effective_worker_count(target_shoes: f64) -> usize {
    match validate_target_shoes(target_shoes) {
        Ok(shoes) => default_worker_count()
            .min(usize::try_from(shoes).unwrap_or(usize::MAX))
            .max(1),
        Err(_) => default_worker_count(),
    }
}

/// Sums snapshots into a fresh accumulator.
pub fn combine_stats<'a>(snapshots: impl IntoIterator<Item = &'a PartialStats>) -> PartialStats {
    let mut combined = PartialStats::default();

    for stats in snapshots {
        combined.total_hands += stats.total_hands;
        combined.total_shoes += stats.total_shoes;
        combined.wins += stats.wins;
        combined.losses += stats.losses;
        combined.pushes += stats.pushes;
        combined.blackjacks += stats.blackjacks;
        combined.surrenders += stats.surrenders;
        combined.doubles += stats.doubles;
        combined.splits += stats.splits;
        combined.net_winnings += stats.net_winnings;
        combined.sum_squared_net_win += stats.sum_squared_net_win;

        for (&count, &frequency) in &stats.true_count_frequency {
            *combined.true_count_frequency.entry(count).or_insert(0) += frequency;
        }

        for (&count, bin) in &stats.true_count_stats {
            let target: &mut TrueCountStats = combined.true_count_stats.entry(count).or_default();
            target.hands += bin.hands;
            target.wins += bin.wins;
            target.losses += bin.losses;
            target.pushes += bin.pushes;
            target.blackjacks += bin.blackjacks;
            target.net_winnings += bin.net_winnings;
            target.total_returns += bin.total_returns;
        }
    }

    combined
}

pub(crate) fn panic_message(payload: Box<dyn Any + Send>) -> String {
    if let Some(message) = payload.downcast_ref::<&str>() {
        (*message).to_string()
    } else if let Some(message) = payload.downcast_ref::<String>() {
        message.clone()
    } else {
        "Unknown error".to_string()
    }
}

/// The body of one worker: plays the task's shoes and posts `start`, `progress` (every 1% of the
/// shoes, capped at 99) and `complete`, or `error` if the task fails. Stops quietly once `stop` is set.
pub fn run_worker_task(
    task: &SimulationTask,
    mut post: impl FnMut(WorkerMessage),
    stop: &AtomicBool,
) {
    let SimulationTask {
        rules,
        target_shoes,
        worker_id,
    } = *task;
    let outcome = catch_unwind(AssertUnwindSafe(|| -> Result<bool, String> {
        post(WorkerMessage::Start {
            worker_id,
            target_shoes,
        });
        let mut game = BlackjackGame::new(rules)?;

        let interval = (target_shoes / 100).max(1);
        let mut last_posted = 0;
        while game.completed_shoes() < target_shoes {
            if stop.load(Ordering::Relaxed) {
                return Ok(false);
            }
            let before = game.completed_shoes();
            game.play_hand();
            let completed = game.completed_shoes();
            if completed != before && completed - last_posted >= interval {
                last_posted = completed;
                post(WorkerMessage::Progress {
                    worker_id,
                    progress: (completed as f64 / target_shoes as f64 * 100.0).min(99.0),
                    partial_stats: game.partial_stats(),
                });
            }
        }
        post(WorkerMessage::Complete {
            worker_id,
            partial_stats: game.partial_stats(),
        });
        Ok(true)
    }));
    let error = match outcome {
        Ok(Ok(_)) => return,
        Ok(Err(message)) => message,
        Err(payload) => panic_message(payload),
    };
    post(WorkerMessage::Error { worker_id, error });
}

#[derive(Clone, Copy, Debug)]
pub struct MultiThreadedSimulator {
    worker_count: usize,
}

impl Default for MultiThreadedSimulator {
    fn default() -> Self {
        MultiThreadedSimulator::new(default_worker_count())
    }
}

impl MultiThreadedSimulator {
    pub fn new(worker_count: usize) -> Self {
        MultiThreadedSimulator {
            worker_count: worker_count.max(1),
        }
    }

    /// Splits the shoes across workers, reports merged live stats through `on_progress`
    /// (progress capped at 99 until every worker is done) and returns the merged result.
    /// Returns `Aborted` soon after `abort` is set. Blocks until the run settles.
    pub fn run_simulation(
        &self,
        rules: &BlackjackRules,
        target_shoes: f64,
        mut on_progress: impl FnMut(f64, &SimulationStats),
        abort: &AtomicBool,
    ) -> Result<SimulationStats, SimulationError> {
        let target_shoes = validate_target_shoes(target_shoes)?;
        if abort.load(Ordering::Relaxed) {
            return Err(SimulationError::Aborted);
        }

        let worker_count = self
            .worker_count
            .min(usize::try_from(target_shoes).unwrap_or(usize::MAX));
        let shoes_per_worker = target_shoes / worker_count as u64;
        let remainder_shoes = (target_shoes % worker_count as u64) as usize;
        let stop = AtomicBool::new(false);

        thread::scope(|scope| {
            let (sender, receiver) = mpsc::channel::<WorkerMessage>();
            for worker_id in 0..worker_count {
                let task = SimulationTask {
                    rules: *rules,
                    target_shoes: shoes_per_worker + u64::from(worker_id < remainder_shoes),
                    worker_id,
                };
                let sender = sender.clone();
                let stop = &stop;
                scope.spawn(move || {
                    run_worker_task(
                        &task,
                        |message| {
                            // The receiver is gone once the run has settled.
                            let _ = sender.send(message);
                        },
                        stop,
                    );
                });
            }
            drop(sender);

            let mut latest_snapshots: BTreeMap<usize, PartialStats> = BTreeMap::new();
            let mut complete_snapshots: BTreeMap<usize, PartialStats> = BTreeMap::new();
            let mut worker_progress = vec![0.0; worker_count];

            let result = loop {
                if abort.load(Ordering::Relaxed) {
                    break Err(SimulationError::Aborted);
                }
                let message = match receiver.recv_timeout(Duration::from_millis(20)) {
                    Ok(message) => message,
                    Err(mpsc::RecvTimeoutError::Timeout) => continue,
                    Err(mpsc::RecvTimeoutError::Disconnected) => {
                        break Err(SimulationError::Failed(
                            "Workers stopped without a result".to_string(),
                        ));
                    }
                };
                match message {
                    WorkerMessage::Start { .. } => {}
                    WorkerMessage::Progress {
                        worker_id,
                        progress,
                        partial_stats,
                    } => {
                        worker_progress[worker_id] = progress;
                        latest_snapshots.insert(worker_id, partial_stats);
                        let average =
                            worker_progress.iter().sum::<f64>() / worker_progress.len() as f64;
                        on_progress(
                            average.min(99.0),
                            &finalize_stats(&combine_stats(latest_snapshots.values())),
                        );
                    }
                    WorkerMessage::Complete {
                        worker_id,
                        partial_stats,
                    } => {
                        complete_snapshots.insert(worker_id, partial_stats);
                        if complete_snapshots.len() == worker_count {
                            let final_stats =
                                finalize_stats(&combine_stats(complete_snapshots.values()));
                            on_progress(100.0, &final_stats);
                            break Ok(final_stats);
                        }
                    }
                    WorkerMessage::Error { worker_id, error } => {
                        break Err(SimulationError::Worker {
                            id: worker_id,
                            message: error,
                        });
                    }
                }
            };

            // Workers still running stop at their next round; the scope then joins them.
            stop.store(true, Ordering::Relaxed);
            result
        })
    }
}

/// Runs a simulation across up to 8 worker threads.
pub fn run_simulation_multi_threaded(
    rules: &BlackjackRules,
    target_shoes: f64,
    on_progress: impl FnMut(f64, &SimulationStats),
    abort: &AtomicBool,
) -> Result<SimulationStats, SimulationError> {
    MultiThreadedSimulator::default().run_simulation(rules, target_shoes, on_progress, abort)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::DEFAULT_RULES;

    fn snap(total_hands: u64) -> PartialStats {
        PartialStats {
            total_hands,
            total_shoes: 1,
            ..PartialStats::default()
        }
    }

    fn tcs(hands: u64) -> TrueCountStats {
        TrueCountStats {
            hands,
            wins: hands,
            net_winnings: hands as f64,
            total_returns: hands as f64,
            ..TrueCountStats::default()
        }
    }

    // Runs one worker task with worker id 2 and collects its messages.
    fn run(target_shoes: u64) -> Vec<WorkerMessage> {
        let task = SimulationTask {
            rules: DEFAULT_RULES,
            target_shoes,
            worker_id: 2,
        };
        let mut messages = Vec::new();
        run_worker_task(
            &task,
            |message| messages.push(message),
            &AtomicBool::new(false),
        );
        messages
    }

    fn progress_values(messages: &[WorkerMessage]) -> Vec<f64> {
        messages
            .iter()
            .filter_map(|message| match message {
                WorkerMessage::Progress { progress, .. } => Some(*progress),
                _ => None,
            })
            .collect()
    }

    fn worker_id(message: &WorkerMessage) -> usize {
        match message {
            WorkerMessage::Start { worker_id, .. }
            | WorkerMessage::Progress { worker_id, .. }
            | WorkerMessage::Complete { worker_id, .. }
            | WorkerMessage::Error { worker_id, .. } => *worker_id,
        }
    }

    // Runs with a fixed worker count and collects the reported progress.
    fn simulate(
        workers: usize,
        rules: &BlackjackRules,
        target_shoes: f64,
    ) -> (
        Result<SimulationStats, SimulationError>,
        Vec<(f64, SimulationStats)>,
    ) {
        let mut reports = Vec::new();
        let result = MultiThreadedSimulator::new(workers).run_simulation(
            rules,
            target_shoes,
            |progress, stats| reports.push((progress, stats.clone())),
            &AtomicBool::new(false),
        );
        (result, reports)
    }

    #[test]
    fn worker_count_is_capped_by_hardware_8_and_target_shoes() {
        let default = default_worker_count();
        assert!((1..=MAX_WORKERS).contains(&default));
        assert_eq!(MAX_WORKERS, 8);
        assert_eq!(get_effective_worker_count(1000.0), default);
        assert_eq!(get_effective_worker_count(3.0), default.min(3));
        assert_eq!(get_effective_worker_count(1.0), 1);
    }

    #[test]
    fn worker_count_ignores_invalid_target_shoes() {
        let default = default_worker_count();
        assert_eq!(get_effective_worker_count(0.0), default);
        assert_eq!(get_effective_worker_count(f64::NAN), default);
        assert_eq!(get_effective_worker_count(-1.0), default);
        assert_eq!(get_effective_worker_count(1.5), default);
    }

    #[test]
    fn reports_support() {
        assert!(is_multi_threaded_supported());
    }

    #[test]
    fn validates_target_shoes() {
        assert_eq!(validate_target_shoes(1.0), Ok(1));
        assert_eq!(validate_target_shoes(100_000.0), Ok(100_000));
        for bad in [0.0, -1.0, 1.5, f64::INFINITY, f64::NEG_INFINITY, 1e30] {
            assert_eq!(
                validate_target_shoes(bad),
                Err(SimulationError::InvalidTargetShoes(bad))
            );
        }
        assert!(
            matches!(validate_target_shoes(f64::NAN), Err(SimulationError::InvalidTargetShoes(value)) if value.is_nan())
        );
    }

    #[test]
    fn rejects_invalid_target_shoes_without_starting_workers() {
        for bad in [0.0, -1.0, 1.5, f64::NAN] {
            let (result, reports) = simulate(4, &DEFAULT_RULES, bad);
            let error = result.unwrap_err();
            assert!(
                matches!(error, SimulationError::InvalidTargetShoes(_)),
                "{error:?}"
            );
            assert_eq!(error.name(), "RangeError");
            assert!(error.to_string().contains("targetShoes"), "{error}");
            assert!(reports.is_empty());
        }
        let (result, _) = simulate(4, &DEFAULT_RULES, 1.5);
        assert_eq!(
            result.unwrap_err().to_string(),
            "targetShoes must be a positive integer, got 1.5"
        );
        let (result, _) = simulate(4, &DEFAULT_RULES, f64::NAN);
        assert_eq!(
            result.unwrap_err().to_string(),
            "targetShoes must be a positive integer, got NaN"
        );

        // Invalid shoes are reported even when the run is also aborted
        let result = MultiThreadedSimulator::new(4).run_simulation(
            &DEFAULT_RULES,
            0.0,
            |_, _| {},
            &AtomicBool::new(true),
        );
        assert_eq!(result, Err(SimulationError::InvalidTargetShoes(0.0)));
    }

    #[test]
    fn rejects_when_pre_aborted() {
        let mut calls = 0;
        let abort = AtomicBool::new(true);
        let result = MultiThreadedSimulator::new(4).run_simulation(
            &DEFAULT_RULES,
            5.0,
            |_, _| calls += 1,
            &abort,
        );
        assert_eq!(result, Err(SimulationError::Aborted));
        assert_eq!(SimulationError::Aborted.name(), "AbortError");
        assert_eq!(calls, 0);
    }

    #[test]
    fn runs_on_a_single_worker() {
        let (result, _) = simulate(1, &DEFAULT_RULES, 1.0);
        assert_eq!(result.unwrap().total_shoes, 1);
        // A worker count of zero is raised to one
        let (result, _) = simulate(0, &DEFAULT_RULES, 2.0);
        assert_eq!(result.unwrap().total_shoes, 2);
    }

    #[test]
    fn splits_work_and_plays_exactly_the_requested_shoes() {
        for (workers, shoes) in [(2, 5), (3, 10), (8, 3), (4, 4)] {
            let (result, reports) = simulate(workers, &DEFAULT_RULES, shoes as f64);
            let stats = result.unwrap();
            assert_eq!(stats.total_shoes, shoes, "{workers} workers");
            assert!(stats.total_hands >= 30 * shoes, "{workers} workers");
            assert_eq!(
                stats.true_count_frequency.values().sum::<u64>(),
                stats.total_hands
            );
            assert_eq!(reports.last().unwrap(), &(100.0, stats));
        }
    }

    #[test]
    fn splits_shoes_evenly_with_the_remainder_on_the_first_workers() {
        // The split run_simulation hands to its workers
        let split = |target: u64, workers: u64| -> Vec<u64> {
            (0..workers)
                .map(|id| target / workers + u64::from(id < target % workers))
                .collect()
        };
        assert_eq!(split(5, 2), [3, 2]);
        assert_eq!(split(10, 3), [4, 3, 3]);

        // Each worker plays exactly its share
        for (id, shoes) in split(5, 2).into_iter().enumerate() {
            let task = SimulationTask {
                rules: DEFAULT_RULES,
                target_shoes: shoes,
                worker_id: id,
            };
            let mut messages = Vec::new();
            run_worker_task(
                &task,
                |message| messages.push(message),
                &AtomicBool::new(false),
            );
            assert_eq!(
                messages[0],
                WorkerMessage::Start {
                    worker_id: id,
                    target_shoes: shoes
                }
            );
            match messages.last().unwrap() {
                WorkerMessage::Complete {
                    worker_id,
                    partial_stats,
                } => {
                    assert_eq!(*worker_id, id);
                    assert_eq!(partial_stats.total_shoes, shoes);
                }
                other => panic!("unexpected message {other:?}"),
            }
        }
    }

    #[test]
    fn reports_live_stats_with_progress_capped_at_99_then_100() {
        let (result, reports) = simulate(2, &DEFAULT_RULES, 400.0);
        let stats = result.unwrap();
        assert_eq!(stats.total_shoes, 400);
        assert!(reports.len() > 2);
        let (last, live) = reports.split_last().unwrap();
        assert_eq!(last, &(100.0, stats.clone()));
        let mut previous = 0.0;
        for (progress, live_stats) in live {
            assert!(*progress > 0.0 && *progress <= 99.0, "{progress}");
            assert!(*progress >= previous, "{progress} after {previous}");
            previous = *progress;
            assert!(live_stats.total_hands > 0 && live_stats.total_hands <= stats.total_hands);
            assert!(live_stats.total_shoes <= 400);
        }
    }

    #[test]
    fn live_stats_merge_the_latest_snapshot_of_each_worker() {
        let w0 = snap(150);
        let w1 = PartialStats {
            wins: 30,
            losses: 10,
            net_winnings: -10.0,
            ..snap(50)
        };
        let live = finalize_stats(&combine_stats([&w0, &w1]));
        assert_eq!(live.total_hands, 200);
        assert!((live.win_rate - 75.0).abs() < 0.005);
        assert!((live.house_edge - 5.0).abs() < 0.005);

        let result = finalize_stats(&combine_stats([&snap(300), &snap(200)]));
        assert_eq!(result.total_hands, 500);
        assert_eq!(result.total_shoes, 2);
    }

    #[test]
    fn merges_sum_squared_net_win_across_workers() {
        let w0 = PartialStats {
            net_winnings: 2.0,
            sum_squared_net_win: 2.0,
            ..snap(2)
        };
        let w1 = PartialStats {
            net_winnings: -1.0,
            sum_squared_net_win: 5.0,
            ..snap(2)
        };
        let result = finalize_stats(&combine_stats([&w0, &w1]));
        assert_eq!(result.sum_squared_net_win, 7.0);
        assert_eq!(result.total_hands, 4);
        let expected = (7.0_f64 / 4.0 - (1.0_f64 / 4.0).powi(2)).sqrt();
        assert!((result.standard_deviation - expected).abs() < 5e-11);
    }

    #[test]
    fn merges_true_count_maps_and_computes_bet_size() {
        let w0 = PartialStats {
            true_count_frequency: BTreeMap::from([(6, 2), (1, 1)]),
            true_count_stats: BTreeMap::from([(6, tcs(2))]),
            ..snap(10)
        };
        let w1 = PartialStats {
            true_count_frequency: BTreeMap::from([(6, 3)]),
            true_count_stats: BTreeMap::from([(6, tcs(3))]),
            ..snap(10)
        };
        let combined = combine_stats([&w0, &w1]);
        let result = finalize_stats(&combined);
        assert_eq!(
            result.true_count_frequency,
            BTreeMap::from([(6, 5), (1, 1)])
        );
        assert_eq!(result.true_count_stats[&6].hands, 5);
        assert_eq!(result.true_count_stats[&6].bet_amount, 8.0);
        assert_eq!(result.true_count_stats[&6].win_rate, 100.0);
        assert_eq!(combined.true_count_stats[&6], tcs(5));
    }

    #[test]
    fn combines_every_counter_and_leaves_inputs_unchanged() {
        let w = PartialStats {
            total_hands: 10,
            total_shoes: 1,
            wins: 2,
            losses: 3,
            pushes: 4,
            blackjacks: 5,
            surrenders: 6,
            doubles: 7,
            splits: 8,
            net_winnings: 1.5,
            sum_squared_net_win: 2.5,
            true_count_frequency: BTreeMap::from([(-1, 9)]),
            true_count_stats: BTreeMap::from([(-1, tcs(9))]),
        };
        let before = w.clone();
        let combined = combine_stats([&w, &w]);
        assert_eq!(w, before);
        let expected = PartialStats {
            total_hands: 20,
            total_shoes: 2,
            wins: 4,
            losses: 6,
            pushes: 8,
            blackjacks: 10,
            surrenders: 12,
            doubles: 14,
            splits: 16,
            net_winnings: 3.0,
            sum_squared_net_win: 5.0,
            true_count_frequency: BTreeMap::from([(-1, 18)]),
            true_count_stats: BTreeMap::from([(-1, tcs(18))]),
        };
        assert_eq!(combined, expected);
        assert_eq!(combine_stats([]), PartialStats::default());
    }

    #[test]
    fn rejects_on_worker_error_without_reporting_progress() {
        let rules = BlackjackRules {
            deck_count: 3,
            ..DEFAULT_RULES
        };
        let (result, reports) = simulate(2, &rules, 4.0);
        let error = result.unwrap_err();
        match &error {
            SimulationError::Worker { id, message } => {
                assert!(*id < 2);
                assert!(message.contains("No strategy chart for"), "{message}");
                assert_eq!(error.to_string(), format!("Worker {id} error: {message}"));
            }
            other => panic!("unexpected error {other:?}"),
        }
        assert_eq!(error.name(), "Error");
        assert!(reports.is_empty());
    }

    #[test]
    fn aborts_mid_run_from_the_progress_callback() {
        let abort = AtomicBool::new(false);
        let mut calls = 0;
        let result = MultiThreadedSimulator::new(2).run_simulation(
            &DEFAULT_RULES,
            1_000_000.0,
            |_, _| {
                calls += 1;
                abort.store(true, Ordering::Relaxed);
            },
            &abort,
        );
        assert_eq!(result, Err(SimulationError::Aborted));
        assert_eq!(calls, 1);
    }

    #[test]
    fn aborts_mid_run_from_another_thread() {
        let abort = AtomicBool::new(false);
        let result = thread::scope(|scope| {
            scope.spawn(|| {
                thread::sleep(Duration::from_millis(50));
                abort.store(true, Ordering::Relaxed);
            });
            MultiThreadedSimulator::new(2).run_simulation(
                &DEFAULT_RULES,
                100_000_000.0,
                |_, _| {},
                &abort,
            )
        });
        assert_eq!(result, Err(SimulationError::Aborted));
    }

    #[test]
    fn default_runner_completes() {
        let mut last = 0.0;
        let stats = run_simulation_multi_threaded(
            &DEFAULT_RULES,
            20.0,
            |progress, _| last = progress,
            &AtomicBool::new(false),
        )
        .unwrap();
        assert_eq!(stats.total_shoes, 20);
        assert_eq!(last, 100.0);
    }

    #[test]
    fn worker_posts_start_progress_complete() {
        let messages = run(3);
        assert_eq!(
            messages[0],
            WorkerMessage::Start {
                worker_id: 2,
                target_shoes: 3
            }
        );
        let values = progress_values(&messages);
        assert_eq!(values.len(), 3);
        assert!((values[0] - 33.333).abs() < 0.005);
        assert!((values[1] - 66.666).abs() < 0.005);
        assert!((values[2] - 99.0).abs() < 0.000_005);
        assert_eq!(messages.len(), 5);
        match messages.last().unwrap() {
            WorkerMessage::Complete { partial_stats, .. } => {
                assert_eq!(partial_stats.total_shoes, 3);
                assert!(partial_stats.total_hands > 0);
                let json = serde_json::to_value(partial_stats).unwrap();
                let mut fields: Vec<&str> = json
                    .as_object()
                    .unwrap()
                    .keys()
                    .map(String::as_str)
                    .collect();
                fields.sort_unstable();
                let mut expected = [
                    "totalHands",
                    "totalShoes",
                    "wins",
                    "losses",
                    "pushes",
                    "blackjacks",
                    "surrenders",
                    "doubles",
                    "splits",
                    "netWinnings",
                    "sumSquaredNetWin",
                    "trueCountFrequency",
                    "trueCountStats",
                ];
                expected.sort_unstable();
                assert_eq!(fields, expected);
            }
            other => panic!("unexpected message {other:?}"),
        }
        assert!(messages.iter().all(|message| worker_id(message) == 2));
    }

    #[test]
    fn worker_progress_snapshots_grow_to_the_final_stats() {
        let messages = run(3);
        let mut shoes = Vec::new();
        for message in &messages {
            if let WorkerMessage::Progress { partial_stats, .. } = message {
                shoes.push(partial_stats.total_shoes);
            }
        }
        assert_eq!(shoes, [1, 2, 3]);
        let (
            WorkerMessage::Progress {
                partial_stats: last_progress,
                ..
            },
            WorkerMessage::Complete { partial_stats, .. },
        ) = (&messages[3], &messages[4])
        else {
            panic!("unexpected messages {messages:?}");
        };
        assert_eq!(last_progress, partial_stats);
    }

    #[test]
    fn worker_throttles_progress_for_larger_runs() {
        let values = progress_values(&run(250));
        assert_eq!(values.len(), 125);
        assert!(values.iter().all(|&progress| progress <= 99.0));
    }

    #[test]
    fn worker_posts_error_for_a_panic_with_a_message() {
        let task = SimulationTask {
            rules: DEFAULT_RULES,
            target_shoes: 3,
            worker_id: 2,
        };
        for owned in [false, true] {
            let mut messages = Vec::new();
            let post = |message: WorkerMessage| {
                if matches!(message, WorkerMessage::Progress { .. }) {
                    if owned {
                        std::panic::panic_any("boom".to_string());
                    }
                    panic!("boom");
                }
                messages.push(message);
            };
            run_worker_task(&task, post, &AtomicBool::new(false));
            assert_eq!(
                messages,
                [
                    WorkerMessage::Start {
                        worker_id: 2,
                        target_shoes: 3
                    },
                    WorkerMessage::Error {
                        worker_id: 2,
                        error: "boom".to_string()
                    },
                ],
            );
        }
    }

    #[test]
    fn worker_posts_unknown_error_for_other_panics() {
        let task = SimulationTask {
            rules: DEFAULT_RULES,
            target_shoes: 3,
            worker_id: 2,
        };
        let mut messages = Vec::new();
        let post = |message: WorkerMessage| {
            if matches!(message, WorkerMessage::Progress { .. }) {
                std::panic::panic_any(7_u8);
            }
            messages.push(message);
        };
        run_worker_task(&task, post, &AtomicBool::new(false));
        assert_eq!(
            messages,
            [
                WorkerMessage::Start {
                    worker_id: 2,
                    target_shoes: 3
                },
                WorkerMessage::Error {
                    worker_id: 2,
                    error: "Unknown error".to_string()
                },
            ],
        );
    }

    #[test]
    fn worker_posts_error_without_a_matching_chart() {
        let task = SimulationTask {
            rules: BlackjackRules {
                deck_count: 3,
                ..DEFAULT_RULES
            },
            target_shoes: 3,
            worker_id: 2,
        };
        let mut messages = Vec::new();
        run_worker_task(
            &task,
            |message| messages.push(message),
            &AtomicBool::new(false),
        );
        assert_eq!(
            messages,
            [
                WorkerMessage::Start {
                    worker_id: 2,
                    target_shoes: 3
                },
                WorkerMessage::Error {
                    worker_id: 2,
                    error: "No strategy chart for 3 decks, H17, DAS, NS".to_string()
                },
            ],
        );
    }

    #[test]
    fn worker_stops_quietly_once_stopped() {
        let task = SimulationTask {
            rules: DEFAULT_RULES,
            target_shoes: 3,
            worker_id: 2,
        };
        let mut messages = Vec::new();
        run_worker_task(
            &task,
            |message| messages.push(message),
            &AtomicBool::new(true),
        );
        assert_eq!(
            messages,
            [WorkerMessage::Start {
                worker_id: 2,
                target_shoes: 3
            }]
        );
    }
}
