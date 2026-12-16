//! Runs shoes on the GPU with a compute shader (`gpu_simulator.wgsl`), one shoe per invocation.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::time::{Duration, Instant};

use wgpu::util::DeviceExt;

use crate::betting::calculate_bet_size;
use crate::error::SimulationError;
use crate::multi_threaded_simulator::{combine_stats, validate_target_shoes};
use crate::simulator::finalize_stats;
use crate::strategy_loader::get_strategy;
use crate::types::{BlackjackRules, PartialStats, PeekStyle, SimulationStats, TrueCountStats};

// These mirror the constants of the shader.
const WORKGROUP_SIZE: u32 = 64;
const EUROPEAN: u32 = 1;
const DEALER_HITS_SOFT_17: u32 = 2;
const DOUBLE_AFTER_SPLIT: u32 = 4;
const RESPLIT_ACES: u32 = 8;
const HIT_SPLIT_ACES: u32 = 16;
const LATE_SURRENDER: u32 = 32;
const RUN_COUNTERS: usize = 6;
const BIN_COUNTERS: usize = 6;
const BIN_OFFSET: i32 = 52;
const COUNTERS: usize = RUN_COUNTERS + BIN_COUNTERS * (2 * BIN_OFFSET as usize + 1);
const RESULT_BYTES: u64 = COUNTERS as u64 * 4;
const PARAM_WORDS: usize = 8 + 17 * 4;

// A batch is one dispatch. The first is small; later ones are sized to take BATCH_TIME, which keeps
// the display responsive, stays far below driver timeouts and bounds the delay of a stop.
const FIRST_BATCH: u32 = 4096;
const BATCH_TIME: Duration = Duration::from_millis(50);
const MAX_BATCH_GROWTH: f64 = 8.0;
// No 32-bit counter can overflow in this many shoes (sum of squares is kept in 64 bits).
const MAX_BATCH: u32 = 1 << 20;
const BATCH_TIMEOUT: Duration = Duration::from_secs(60);

// The shader packs card counts into bytes, which limits the shoe.
const MAX_DECKS: u32 = 6;

const REQUIRED_LIMITS: wgpu::Limits = wgpu::Limits::downlevel_defaults();

type Fault = Arc<Mutex<Option<String>>>;

/// A GPU with the simulation shader loaded.
pub struct GpuSimulator {
    adapter: wgpu::AdapterInfo,
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::ComputePipeline,
    // First error the device reported outside of a call.
    fault: Fault,
}

// Buffers of one run.
struct Buffers {
    params: wgpu::Buffer,
    results: wgpu::Buffer,
    readback: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
}

fn to_bytes(words: &[u32]) -> Vec<u8> {
    words.iter().flat_map(|word| word.to_ne_bytes()).collect()
}

fn record_fault(fault: &Fault, message: String) {
    fault
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get_or_insert(message);
}

fn gpu_error(error: impl std::fmt::Display) -> SimulationError {
    SimulationError::Gpu(error.to_string())
}

// Preference order of an adapter; native APIs go before OpenGL for the same kind of device.
fn rank(info: &wgpu::AdapterInfo) -> (u8, bool) {
    let kind = match info.device_type {
        wgpu::DeviceType::DiscreteGpu => 0,
        wgpu::DeviceType::IntegratedGpu => 1,
        wgpu::DeviceType::VirtualGpu => 2,
        wgpu::DeviceType::Other => 3,
        wgpu::DeviceType::Cpu => 4,
    };
    (kind, info.backend == wgpu::Backend::Gl)
}

// Adapters able to run compute shaders, best first.
fn enumerate(backends: wgpu::Backends) -> Vec<wgpu::Adapter> {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = backends;
    let instance = wgpu::Instance::new(descriptor);
    let mut adapters = pollster::block_on(instance.enumerate_adapters(backends));
    adapters.retain(|adapter| {
        adapter
            .get_downlevel_capabilities()
            .flags
            .contains(wgpu::DownlevelFlags::COMPUTE_SHADERS)
            && REQUIRED_LIMITS.check_limits(&adapter.limits())
    });
    adapters.sort_by_key(|adapter| rank(&adapter.get_info()));
    adapters
}

impl GpuSimulator {
    /// The best GPU of this machine, or `None` if there is none that can run the simulation.
    /// Software renderers do not count. OpenGL is tried only when no native API has a GPU.
    pub fn new() -> Option<Self> {
        [wgpu::Backends::PRIMARY, wgpu::Backends::GL]
            .into_iter()
            .find_map(|backends| {
                enumerate(backends)
                    .iter()
                    .filter(|adapter| adapter.get_info().device_type != wgpu::DeviceType::Cpu)
                    .find_map(|adapter| Self::with_adapter(adapter).ok())
            })
    }

    /// One simulator (or the reason it cannot be used) per adapter and graphics API, including
    /// software renderers.
    pub fn all() -> Vec<Result<Self, SimulationError>> {
        enumerate(wgpu::Backends::PRIMARY | wgpu::Backends::GL)
            .iter()
            .map(Self::with_adapter)
            .collect()
    }

    fn with_adapter(adapter: &wgpu::Adapter) -> Result<Self, SimulationError> {
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("blackjack"),
            required_limits: REQUIRED_LIMITS,
            ..Default::default()
        }))
        .map_err(gpu_error)?;

        let fault = Fault::default();
        let uncaptured = Arc::clone(&fault);
        device.on_uncaptured_error(Arc::new(move |error: wgpu::Error| {
            record_fault(&uncaptured, error.to_string());
        }));
        let lost = Arc::clone(&fault);
        device.set_device_lost_callback(move |_, message| {
            record_fault(&lost, format!("Device lost: {message}"));
        });

        let module = device.create_shader_module(wgpu::include_wgsl!("gpu_simulator.wgsl"));
        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("play_shoes"),
            layout: None,
            module: &module,
            entry_point: Some("play_shoes"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });
        let simulator = GpuSimulator {
            adapter: adapter.get_info(),
            device,
            queue,
            pipeline,
            fault,
        };
        simulator.check_fault()?;
        Ok(simulator)
    }

    /// Name of the GPU.
    pub fn name(&self) -> &str {
        &self.adapter.name
    }

    /// Graphics API used to reach the GPU.
    pub fn api(&self) -> &'static str {
        self.adapter.backend.to_str()
    }

    /// Makes the simulator report a device error.
    #[cfg(test)]
    pub(crate) fn fail(&self, message: &str) {
        record_fault(&self.fault, message.to_string());
    }

    fn check_fault(&self) -> Result<(), SimulationError> {
        let fault = self.fault.lock().unwrap_or_else(PoisonError::into_inner);
        match &*fault {
            Some(message) => Err(SimulationError::Gpu(message.clone())),
            None => Ok(()),
        }
    }

    fn create_buffers(&self, params: &[u32; PARAM_WORDS]) -> Buffers {
        let params = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("params"),
                contents: &to_bytes(params),
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            });
        let create = |label, usage| {
            self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: RESULT_BYTES,
                usage,
                mapped_at_creation: false,
            })
        };
        let results = create(
            "results",
            wgpu::BufferUsages::STORAGE
                | wgpu::BufferUsages::COPY_SRC
                | wgpu::BufferUsages::COPY_DST,
        );
        let readback = create(
            "readback",
            wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        );
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("play_shoes"),
            layout: &self.pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: params.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: results.as_entire_binding(),
                },
            ],
        });
        Buffers {
            params,
            results,
            readback,
            bind_group,
        }
    }

    // Plays shoes first_shoe..first_shoe + shoe_count and returns their counters.
    fn play_batch(
        &self,
        buffers: &Buffers,
        first_shoe: u64,
        shoe_count: u32,
    ) -> Result<PartialStats, SimulationError> {
        let range = [first_shoe as u32, (first_shoe >> 32) as u32, shoe_count];
        // After the seed, which takes the first two words.
        self.queue
            .write_buffer(&buffers.params, 8, &to_bytes(&range));

        let mut encoder = self.device.create_command_encoder(&Default::default());
        encoder.clear_buffer(&buffers.results, 0, None);
        {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &buffers.bind_group, &[]);
            pass.dispatch_workgroups(shoe_count.div_ceil(WORKGROUP_SIZE), 1, 1);
        }
        encoder.copy_buffer_to_buffer(&buffers.results, 0, &buffers.readback, 0, RESULT_BYTES);
        let submission = self.queue.submit([encoder.finish()]);

        let (sender, receiver) = mpsc::channel();
        buffers
            .readback
            .map_async(wgpu::MapMode::Read, .., move |result| {
                // The receiver is gone if the wait below failed.
                let _ = sender.send(result);
            });
        self.device
            .poll(wgpu::PollType::Wait {
                submission_index: submission,
                timeout: Some(BATCH_TIMEOUT),
            })
            .map_err(gpu_error)?;
        self.check_fault()?;
        receiver
            .recv_timeout(BATCH_TIMEOUT)
            .map_err(gpu_error)?
            .map_err(gpu_error)?;

        let counters: Vec<u32> = {
            let bytes = buffers.readback.get_mapped_range(..).map_err(gpu_error)?;
            let (words, _) = bytes.as_chunks::<4>();
            words.iter().map(|word| u32::from_ne_bytes(*word)).collect()
        };
        buffers.readback.unmap();

        let stats = read_counters(&counters);
        if stats.total_shoes != u64::from(shoe_count) {
            return Err(SimulationError::Gpu(format!(
                "{} played {} of {shoe_count} shoes",
                self.name(),
                stats.total_shoes
            )));
        }
        Ok(stats)
    }

    /// Plays exactly `target_shoes` shoes, reporting live stats through `on_progress` (100 with the
    /// final stats last). The result depends only on the rules, the shoe count and the seed.
    /// Returns `Aborted` soon after `abort` is set. Blocks until the run settles.
    pub fn run_simulation(
        &self,
        rules: &BlackjackRules,
        target_shoes: f64,
        seed: u64,
        mut on_progress: impl FnMut(f64, &SimulationStats),
        abort: &AtomicBool,
    ) -> Result<SimulationStats, SimulationError> {
        let target_shoes = validate_target_shoes(target_shoes)?;
        if abort.load(Ordering::Relaxed) {
            return Err(SimulationError::Aborted);
        }
        let params = build_params(rules, seed).map_err(SimulationError::Failed)?;
        let buffers = self.create_buffers(&params);

        let mut total = PartialStats::default();
        let mut batch = FIRST_BATCH;
        while total.total_shoes < target_shoes {
            if abort.load(Ordering::Relaxed) {
                return Err(SimulationError::Aborted);
            }
            let remaining = target_shoes - total.total_shoes;
            let shoes = u32::try_from(remaining).map_or(batch, |remaining| remaining.min(batch));
            let started = Instant::now();
            let stats = self.play_batch(&buffers, total.total_shoes, shoes)?;
            batch = next_batch(shoes, started.elapsed());

            total = combine_stats([&total, &stats]);
            if total.total_shoes < target_shoes {
                on_progress(
                    (total.total_shoes as f64 / target_shoes as f64 * 100.0).min(99.0),
                    &finalize_stats(&total),
                );
            }
        }

        let final_stats = finalize_stats(&total);
        on_progress(100.0, &final_stats);
        Ok(final_stats)
    }
}

// Size of the batch after one of `shoes` shoes that took `elapsed`: whole workgroups.
fn next_batch(shoes: u32, elapsed: Duration) -> u32 {
    let growth = BATCH_TIME.as_secs_f64() / elapsed.as_secs_f64().max(1e-6);
    let target = f64::from(shoes) * growth.min(MAX_BATCH_GROWTH);
    (target as u32)
        .clamp(WORKGROUP_SIZE, MAX_BATCH)
        .next_multiple_of(WORKGROUP_SIZE)
}

// The shader's `Params`, with an empty shoe range.
fn build_params(rules: &BlackjackRules, seed: u64) -> Result<[u32; PARAM_WORDS], String> {
    let cut = (rules.penetration * 52.0).floor();
    if !(1..=MAX_DECKS).contains(&rules.deck_count) || cut.is_nan() || cut < 1.0 {
        return Err(format!(
            "The GPU cannot play {} decks with {} left at reshuffle",
            rules.deck_count, rules.penetration
        ));
    }
    let flags = [
        (rules.peek_style == PeekStyle::European, EUROPEAN),
        (rules.dealer_hits_soft17, DEALER_HITS_SOFT_17),
        (rules.double_after_split, DOUBLE_AFTER_SPLIT),
        (rules.resplit_aces, RESPLIT_ACES),
        (rules.hit_after_split_aces, HIT_SPLIT_ACES),
        (rules.late_surrender, LATE_SURRENDER),
    ];
    let mut params = [0; PARAM_WORDS];
    params[0] = seed as u32;
    params[1] = (seed >> 32) as u32;
    params[5] = rules.deck_count;
    params[6] = cut as u32;
    params[7] = flags.iter().map(|&(on, flag)| u32::from(on) * flag).sum();
    let charts = get_strategy(rules)?.packed_rows();
    params[8..8 + charts.len()].copy_from_slice(&charts);
    Ok(params)
}

// Net wins are counted in half units, their squares in quarter units.
fn read_counters(counters: &[u32]) -> PartialStats {
    let (run, bins) = counters.split_at(RUN_COUNTERS);
    let mut stats = PartialStats {
        total_shoes: u64::from(run[0]),
        surrenders: u64::from(run[1]),
        doubles: u64::from(run[2]),
        splits: u64::from(run[3]),
        sum_squared_net_win: ((u64::from(run[5]) << 32) + u64::from(run[4])) as f64 / 4.0,
        true_count_frequency: BTreeMap::new(),
        true_count_stats: BTreeMap::new(),
        ..PartialStats::default()
    };
    let (bins, _) = bins.as_chunks::<BIN_COUNTERS>();
    for (true_count, &[rounds, wins, losses, pushes, blackjacks, net]) in (-BIN_OFFSET..).zip(bins)
    {
        if rounds == 0 {
            continue;
        }
        let net_winnings = f64::from(net.cast_signed()) / 2.0;
        let bet_amount = calculate_bet_size(true_count);
        let bin = TrueCountStats {
            hands: u64::from(rounds),
            wins: u64::from(wins),
            losses: u64::from(losses),
            pushes: u64::from(pushes),
            blackjacks: u64::from(blackjacks),
            net_winnings,
            win_rate: 0.0,
            bet_amount,
            total_returns: net_winnings * bet_amount,
        };
        stats.total_hands += bin.hands;
        stats.wins += bin.wins;
        stats.losses += bin.losses;
        stats.pushes += bin.pushes;
        stats.blackjacks += bin.blackjacks;
        stats.net_winnings += bin.net_winnings;
        stats.true_count_frequency.insert(true_count, bin.hands);
        stats.true_count_stats.insert(true_count, bin);
    }
    stats
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::DEFAULT_RULES;

    #[test]
    fn batches_grow_toward_the_time_target_in_whole_workgroups() {
        let after = |shoes, millis| next_batch(shoes, Duration::from_millis(millis));
        assert_eq!(after(64_000, 50), 64_000);
        assert_eq!(after(64_000, 100), 32_000);
        assert_eq!(after(64_000, 25), 128_000);
        // Growth, size and alignment limits
        assert_eq!(after(4096, 0), 32_768);
        assert_eq!(after(MAX_BATCH, 10), MAX_BATCH);
        assert_eq!(after(64, 60_000), WORKGROUP_SIZE);
        assert_eq!(after(100, 50), 128);
        // One dispatch dimension allows 65535 workgroups
        const { assert!(MAX_BATCH / WORKGROUP_SIZE <= 65_535) };
    }

    #[test]
    fn counters_of_a_batch_cannot_overflow() {
        // A round takes at least 4 cards, has at most 4 hands and nets at most 16 half units
        let rounds = u64::from(MAX_BATCH) * u64::from(MAX_DECKS) * 52 / 4;
        assert!(rounds * 4 < u64::from(u32::MAX));
        assert!(rounds * 16 <= i32::MAX as u64);
    }

    #[test]
    fn params_follow_the_shader_layout() {
        let rules = BlackjackRules {
            peek_style: PeekStyle::European,
            late_surrender: true,
            ..DEFAULT_RULES
        };
        let params = build_params(&rules, 0x1_0000_0002).unwrap();
        assert_eq!(params[..5], [2, 1, 0, 0, 0]);
        assert_eq!(params[5..7], [6, 104]);
        assert_eq!(
            params[7],
            EUROPEAN | DEALER_HITS_SOFT_17 | DOUBLE_AFTER_SPLIT | LATE_SURRENDER
        );
        let charts = get_strategy(&rules).unwrap().packed_rows();
        assert_eq!(params[8..8 + charts.len()], charts);
    }

    #[test]
    fn reads_counters_into_stats() {
        let mut counters = vec![0; COUNTERS];
        counters[..RUN_COUNTERS].copy_from_slice(&[1, 2, 3, 4, 6, 1]);
        let bin = |true_count: i32| RUN_COUNTERS + BIN_COUNTERS * (true_count + 52) as usize;
        counters[bin(-52)..][..6].copy_from_slice(&[1, 0, 1, 0, 0, (-2_i32).cast_unsigned()]);
        counters[bin(2)..][..6].copy_from_slice(&[5, 3, 1, 2, 1, 7]);
        counters[bin(52)] = 1;

        let stats = read_counters(&counters);
        assert_eq!(stats.total_shoes, 1);
        assert_eq!((stats.surrenders, stats.doubles, stats.splits), (2, 3, 4));
        assert_eq!(stats.sum_squared_net_win, (4_294_967_296.0 + 6.0) / 4.0);
        assert_eq!(stats.total_hands, 7);
        assert_eq!((stats.wins, stats.losses), (3, 2));
        assert_eq!((stats.pushes, stats.blackjacks), (2, 1));
        assert_eq!(stats.net_winnings, 2.5);
        assert_eq!(
            stats.true_count_frequency,
            BTreeMap::from([(-52, 1), (2, 5), (52, 1)])
        );
        assert_eq!(stats.true_count_stats[&2].net_winnings, 3.5);
        assert_eq!(stats.true_count_stats[&2].total_returns, 7.0);
        assert_eq!(stats.true_count_stats[&-52].net_winnings, -1.0);
    }
}
