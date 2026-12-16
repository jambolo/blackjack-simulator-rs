# Design

This document explains how Blackjack Simulator (Native) works: how the UI talks to the Rust backend, how a run is split across the GPU or worker threads, how each round is played, how strategy decisions are made, and how statistics are computed. For building and contributing, see [DEVELOPMENT.md](../DEVELOPMENT.md).

## Goals

- Estimate the house edge of a rule set by simulating large numbers of rounds of basic-strategy play.
- Show how the player's expectation varies with the Hi-Lo true count.
- Behave and look exactly like the TypeScript original ([blackjack-simulator](https://github.com/jambolo/blackjack-simulator)), with all logic in Rust and only the UI in TypeScript.
- Run entirely on the user's machine, fast enough to simulate 100,000+ shoes interactively.

## Overview

```text
┌──────────────────────── Webview (TypeScript) ───────────────┐
│ App.tsx                                                      │
│   rules, shoeCount (localStorage)                            │
│        │ api.runSimulation()            ▲ progress, report   │
└────────┼────────────────────────────────┼────────────────────┘
         ▼ invoke run_simulation          │ Channel / result
┌──────────────────────── src-tauri (Rust) ───────────────────┐
│ commands: thin wrappers, one abort flag per run              │
└────────┼────────────────────────────────▲────────────────────┘
         ▼                                │
┌──────────────────────── src-core (Rust) ────────────────────┐
│ Backend::run_simulation()                                    │
│   GPU found: GpuSimulator, batches of shoes in a shader      │
│   otherwise: MultiThreadedSimulator                          │
│     splits shoes ─────────┬───────────┬───────────┐          │
│                           ▼           ▼           ▼          │
│                       Worker 0    Worker 1 …  Worker N-1  (N ≤ 8 threads)
│                       BlackjackGame (own Deck, counter, stats)
│                           │ progress (every 1%)   │ final PartialStats
│                           ▼                       ▼          │
│               merge PartialStats → SimulationStats → report  │
└──────────────────────────────────────────────────────────────┘
```

The core in `src-core` has no UI or Tauri dependency, so it is tested and run headless. The UI holds no logic: every computed value it shows comes from a command.

## Backend protocol

`src/api.ts` is the only UI module that calls the backend; `src/types.ts` mirrors the JSON shapes, which serialize in camelCase. The commands are defined in `src-tauri/src/main.rs`:

| Command | Arguments | Result |
| --- | --- | --- |
| `bootstrap` | `storedRules`, `storedSimulationConfig`, `storedBatchCount` (raw stored text or null) | Sanitized rules, config and `batchCount`, the defaults, `shoesPerBatch`, `maxBatchCount`, `validPenetrations`, `multiThreaded`, and `workerCount` for the stored shoe count |
| `strategy_info` | `rules` | `name` and `summary` of the selected chart, or an error message |
| `clamp_shoe_count` | `value` | The value rounded and clamped to 1..100,000,000 |
| `clamp_batch_count` | `value` | The value rounded and clamped to 1..100000 |
| `effective_worker_count` | `shoeCount` | Number of workers a run would use |
| `gpu_name` | none | Name of the GPU runs use, or null if they use worker threads |
| `run_simulation` | `runId`, `rules`, `shoeCount`, `onProgress` (channel) | A `SimulationReport`, or an error `{ name, message }` |
| `stop_simulation` | `runId` | Nothing; the run's `run_simulation` call then fails with `AbortError` |
| `export_results` | `rules`, `simulationConfig`, `results` | `true` once written, `false` if the save dialog was canceled |

A `SimulationReport` holds the final `stats`, the `strategyName`, the `bettingSummary` table, the `trueCountChart` data and `gpuName` (null for a run on worker threads). Progress events on the channel are `{ progress, stats }`.

Errors are shaped like JavaScript errors: `name` is `AbortError`, `RangeError` or `Error`, and `api.ts` turns them into a `DOMException`, `RangeError` or `Error` with the backend's message.

## Data model

Defined in `src-core/src/types.rs`; the UI's copies are in `src/types.ts`.

- **`BlackjackRules`**: `peek_style` (`american`, `european`), `deck_count` (1, 2, 6), `penetration` (0.5–2 decks), `dealer_hits_soft17`, `double_after_split`, `resplit_aces`, `hit_after_split_aces`, `late_surrender`. `valid_penetrations()` lists the penetrations allowed for each deck count.
- **`Card`**: `suit` and `rank` (`A`, `2`–`10`, `J`, `Q`, `K`); `value()` is 11 for an ace and 10 for face cards.
- **`Hand`**: cards (a fixed-capacity `Cards` list, so hands never allocate), `total`, `soft`, `is_blackjack`, `doubled`, `surrendered`, `from_split` (the hand was produced by a split), `split_aces` (the split pair was aces), and `bet` (in units of the initial bet).
- **`GameResult`**: the final player hands, the dealer hand, a per-hand outcome (`win`, `loss`, `push`, `blackjack`), and `net_win` for the round.
- **`SimulationStats`**: totals for the run; `sum_squared_net_win` (Σ netWin² over rounds, in units²); the derived `win_rate`, `house_edge`, `standard_deviation` (per round, in units) and `house_edge_standard_error` (percent); plus `true_count_frequency` and `true_count_stats` keyed by integer (floored) true count. `PartialStats` holds the same raw fields without the derived ones; workers send it and `finalize_stats()` derives the rest. In JSON the field names are camelCase (`sum_squared_net_win`, `true_count_stats`, ...).
- **`TrueCountStats`**: per-true-count hands, outcomes, `net_winnings`, `bet_amount`, and `total_returns`.

## Running a simulation

### Starting

`App.tsx` calls `api.runSimulation(rules, shoeCount, onProgress, abortSignal)`, which invokes `run_simulation` with a fresh run id and a channel for progress. The command runs `Backend::run_simulation(&rules, shoe_count, on_progress, &abort)` on a blocking thread and wraps the finished run with `build_report()`.

- The shoe count must be an integer of at least 1; otherwise the run fails with a `RangeError` (`targetShoes must be a positive integer, got <value>`).
- If the signal is already aborted, `api.runSimulation` rejects with an `AbortError` without calling the backend.
- A worker failure fails the run with `Worker <id> error: <message>`, a GPU failure with `GPU error: <message>`; nothing is re-run.

`simulator::run_simulation()` is a single-threaded runner in batches of 200 shoes with the same progress and abort behavior. The app does not use it; it exists for debugging.

### Choosing the processor

`Backend` (`backend.rs`) looks for a GPU on first use and keeps it for later runs. This can take about a second, so the UI asks for it with `gpu_name` after it is shown. `GpuSimulator::new()` takes the first usable adapter, discrete GPUs before integrated ones. Vulkan, Metal and Direct3D 12 are tried first and OpenGL only if they offer no GPU. Software renderers are skipped because the worker threads are faster. Without a GPU, runs use worker threads. After a GPU error, later runs use worker threads until the app restarts.

### On the GPU

`GpuSimulator` (`gpu_simulator.rs`) runs the WGSL compute shader `gpu_simulator.wgsl` through [wgpu](https://wgpu.rs/), which translates it for each graphics API. The shader needs only baseline WebGPU features and uses only 32-bit integer arithmetic, so every GPU returns the same statistics for the same seed.

- **One shoe per invocation.** Each invocation plays one complete shoe. Its random generator (xoshiro128++) is seeded with a Philox4x32-10 block of the run's 64-bit seed and the shoe's index, so the result does not depend on how shoes are batched. The app uses a random seed for each run.
- **The shoe is a set of counts.** The shader keeps the number of undealt cards of each value, packed into bytes, and draws a random one. This is equivalent to dealing from a shuffled shoe without storing it. If the shoe runs out during a round, it continues with all cards that are not in play, like `Deck`.
- **Play** follows the same steps as `BlackjackGame` (below). `OptimizedBasicStrategy::packed_rows()` supplies the charts.
- **Counting.** The 64 invocations of a workgroup share counters in workgroup memory and add them to the result buffer at the end. Money is counted in half units and its squares in quarter units. `read_counters()` turns the buffer into `PartialStats`; `total_returns` is each bin's net winnings times its bet.
- **Batches.** A batch is one dispatch. The first has 4096 shoes; later ones are sized to take about 50 ms, up to 2^20 shoes. This keeps the display responsive and stays below driver timeouts. After each batch the progress callback is called and the abort flag is checked.

### Splitting the work across threads

`get_effective_worker_count(shoe_count)` returns `min(available_parallelism or 4, 8, shoe_count)` (at least 1). It equals the number of worker threads created. Shoes are divided evenly; the first `shoe_count % workers` workers get one extra.

Each worker is a scoped thread running `run_worker_task(&task, post, &stop)`. The task is a `SimulationTask` (`rules`, `target_shoes`, `worker_id`) and runs its own `BlackjackGame`. Workers share no state except the stop flag, so there is no locking and results are independent.

Each worker shuffles with its own unseeded generator (`rng::create_random_rng`). These runs aren't seeded and can't be reproduced exactly; tests inject `create_seeded_rng`.

### Messages

`run_worker_task` posts `WorkerMessage` values over a channel to the coordinating thread:

| Variant | When | Data |
| --- | --- | --- |
| `Start` | Worker begins | `target_shoes` |
| `Progress` | Every 1% of the worker's shoes, capped at 99 | `progress`, `partial_stats` |
| `Complete` | Worker finishes | `partial_stats` |
| `Error` | The task fails or panics | `error` message |

### Progress

The simulator keeps each worker's latest `partial_stats` snapshot (replaced, not added). On each `Progress` message it sums the latest snapshots and passes the live stats to the progress callback with the average progress across workers, capped at 99% until all workers finish. The shell forwards each update to the UI over the channel.

### Merging results

When every worker has sent `Complete`, the final snapshots are summed by `combine_stats()`: counters are added and the true-count maps are merged key by key. `finalize_stats()` derives win rate, house edge, and standard deviation from the totals, the callback is called with `(100, final)`, and the run returns. `api.runSimulation` makes sure the UI sees the 100% update before the promise resolves, and ignores channel messages that arrive after it settles.

### Canceling

Clicking **Stop** aborts the `AbortController`. `api.ts` registers the listener with `{ once: true }`, removes it when the run settles, and on abort invokes `stop_simulation`, which sets the run's abort flag. The shell keeps one flag per run id; a stop that arrives before its run has started is kept. The coordinator checks the flag at least every 20 ms, tells the workers to stop (they check before each round), and returns `Aborted`, which reaches the UI as a `DOMException` named `AbortError`. `App.tsx` treats `AbortError` as a normal stop, shows other errors as `Simulation failed: <message>`, and resets its state in `finally` only for the current run.

## Playing a round

`BlackjackGame::play_hand()` in `src-core/src/simulator.rs` plays one round with a 1-unit initial bet.

1. **Mark the round start.** `Deck::start_round()` records where the round begins. After the round, if fewer than `floor(penetration × 52)` cards remain, the shoe is complete: `total_shoes` is incremented, the shoe is reset and reshuffled in place, and the counter is reset. A run of N shoes plays exactly N complete shoes and no round of shoe N+1. `play_shoes(&mut game, target_shoes, on_shoe_complete)` is the loop used by `run_simulation()` and the tests (the worker task runs the same loop with a stop check); `completed_shoes()` is its cheap accessor, and `partial_stats()`/`stats()` (which build maps) are called only for progress and final results. A round-start reshuffle happens only after `load_cards` with a script shorter than the threshold, and no shoe is counted.
2. **Record the true count.** The floored true count before the deal is stored for the round and counted in `true_count_frequency`.
3. **Deal and play**, by `peek_style`. Every card is counted as soon as it's dealt.
   - **American** (`play_american_round`):
     1. Deal player, dealer, player, dealer. The dealer's first card is the upcard.
     2. **Dealer peek.** If the dealer has blackjack, the round ends: a player blackjack pushes and anything else loses.
     3. **Player plays** each hand (see below).
     4. **Dealer plays** only if at least one player hand is neither busted, surrendered, nor a blackjack.
   - **European / ENHC** (`play_european_round`):
     1. Deal player, dealer, player. The dealer has only the upcard; there is no peek.
     2. **Player plays** each hand (see below).
     3. If any player hand is not busted, the dealer draws a second card. A dealer blackjack beats every hand except a player blackjack (push); doubled and split hands lose their full bet, and a surrender is voided and loses the full bet.
     4. **Dealer plays** on only if the dealer has no blackjack and at least one player hand is neither busted, surrendered, nor a blackjack.

   The dealer hits below 17, and hits soft 17 when `dealer_hits_soft17` is set.
7. **Settle** each hand (see below) and update statistics.

### Deck

`Deck` (`blackjack_engine.rs`) builds `deck_count × 52` cards once, shuffles them in place (Fisher–Yates), and deals by index. `start_round()` marks the round start. If the shoe runs out mid-round, `deal()` reshuffles the discards (the cards dealt before the round) and keeps dealing; it never throws. Cards in play stay out of the reshuffle, and `take_mid_round_reshuffle()` hands them to `deal_counted()`, which resets the Hi-Lo counter and recounts the in-play cards. With no discards (a short `load_cards` script) the full shoe is reshuffled.

### Hand values

`calculate_hand()` counts every ace as 11, then converts aces to 1 while the total exceeds 21. A hand is soft if an ace is still counted as 11. Blackjack is an ace and a ten-value card as a two-card hand that did not come from a split.

### Player decisions

`PlayerLogic::play_player_hands()` processes a list of hands, starting with the original one, with at most 3 splits (4 hands). For each hand:

1. Skip the hand if it is busted, surrendered, or a blackjack.
2. Work out the options. `can_split` needs an equal-value pair, fewer than 3 splits, and (unless the hand is a split-ace hand) `resplit_aces` for aces. `can_surrender` needs the original, non-split two-card hand and `late_surrender`. `can_double` needs two cards and either a hand not from a split or `double_after_split`.
3. If the hand is a split-ace hand and `hit_after_split_aces` is off, it gets exactly one card and stands. The exception is A,A when aces may be resplit and the pair chart says split. This applies to every split-ace hand.
4. Pair chart first. If the hand is a pair and its code is `P` or `Rp`, resolve it. On split, the second card moves to a new hand, each hand gets one card, and the same hand is evaluated again, so it can be resplit. On surrender the hand is done. Otherwise fall through.
5. Resolve the hard or soft chart code: surrender, double (doubles the bet, draws one card, ends the hand), hit (repeat), or stand.

Surrender happens only on the original two-card hand, through `Rh` or `Rs` (hard chart) or `Rp` (pair chart). Soft rows contain no `R` code, so soft hands never surrender.

Hitting repeats until the hand stands or busts, then the next hand is played.

### Settlement

`BlackjackGame::calculate_results()` settles each hand in this order:

| Condition | Outcome | Net (× hand bet) |
| --- | --- | --- |
| Surrendered | loss | −0.5 (−1 against a dealer blackjack, European only) |
| Player busts | loss | −1 |
| Dealer busts | win (or blackjack) | +1 (+1.5 for blackjack) |
| Player blackjack, dealer doesn't have one | blackjack | +1.5 |
| Dealer blackjack, player doesn't have one | loss | −1 |
| Higher total | win / loss | ±1 |
| Equal totals | push | 0 |

## Strategy

### Strategy files

Basic strategy charts live in `src-core/strategies/` as JSON, embedded in the binary with `include_str!`:

```json
{
  "meta": {
    "decks": [4, 8],
    "peek_style": "American",
    "dealer_stands_on_soft_17": false,
    "double_after_split_allowed": true,
    "surrender_allowed": true,
    "surrender_type": "late"
  },
  "dealer_upcards": ["2", "3", "4", "5", "6", "7", "8", "9", "10", "A"],
  "actions": {
    "hard": { "16": { "2": "S", "…": "…", "A": "Rh" } },
    "soft": { "18": { "2": "Ds", "…": "…" } },
    "pair": { "8":  { "2": "P",  "…": "…" } }
  },
  "legend": { "Rh": "Surrender if allowed, otherwise hit" }
}
```

- `hard` is keyed by total (5–21), `soft` by soft total (13–21), and `pair` by rank (`2`–`10`, `A`). Each maps a dealer upcard to an action code.
- Action codes: `H` hit, `S` stand, `P` split, `Dh`/`Ds` double (otherwise hit/stand), and `Rh`/`Rs`/`Rp` surrender (otherwise hit/stand/split).
- `meta` selects the chart (decks range and the three booleans) and sets the display name; `legend` is informational.

There are 48 charts, named `<1D|2D|6D>_<H17|S17>_<DAS|NDAS>_<LS|NS><-american|_ENHC>.json`. The prefix sets `meta.decks`:

| Prefix | `meta.decks` |
| --- | --- |
| `1D` | `[1, 1]` |
| `2D` | `[2, 2]` |
| `6D` | `[4, 8]` (4-8 decks) |

`meta.dealer_stands_on_soft_17` is true iff `S17`, `meta.double_after_split_allowed` iff `DAS`, `meta.surrender_allowed` iff `LS`, `meta.peek_style` is `American` for `-american` and `European` for `_ENHC`. A test checks every file name agrees with its `meta` and that every file in the folder is registered.

### Loading

1. `strategy_registry.rs` embeds all 48 charts at compile time (`STRATEGY_SOURCES`) and parses them on first use. Codes are kept verbatim (`H`, `S`, `P`, `Dh`, `Ds`, `Rh`, `Rs`, `Rp`).
2. `validate_strategy_file(file, label)` checks every chart when the registry loads. Hard rows 5–21, soft rows 13–21, and pair rows 2–10 and `A` must be present, and every row must have all ten upcards 2–10 and `A`. Hard and soft cells allow only `H`, `S`, `Dh`, `Ds`, `Rh`, `Rs`. Pair cells allow `H`, `S`, `P`, `Dh`, `Ds`, `Rh`, `Rs`, `Rp`. A defect is an error naming the chart, section, row, and upcard.
3. After validation, always-hit rows are added for hard 4 and soft 12, the hands (2,2 and A,A) that cannot be split.
4. `select_chart(rules)` picks a chart by `meta`, never by file name: `meta.peek_style` matches `peek_style` (`American`/`European`), `meta.decks[0] <= deck_count <= meta.decks[1]`, `meta.dealer_stands_on_soft_17 == !dealer_hits_soft17`, `meta.double_after_split_allowed == double_after_split`, `meta.surrender_allowed == late_surrender`. Zero matches is the error `No strategy chart for ...`; more than one is `Multiple strategy charts for ...`. There is no fallback. `get_strategy_data(rules)` returns the selected chart's data. The display name is `Basic Strategy - <summary>` and the summary (`<decks>, <H17|S17>, <DAS|NDAS>, <LS|NS>`, plus `, ENHC` for European charts) comes from `meta`.
5. When the registry loads, every UI rule combination (`ui_rule_combinations()`: American/European x 1, 2 and 6 decks x H17/S17 x DAS on/off x late surrender on/off = 48) is passed to the selection. A gap or overlap makes `strategy_charts()` fail for every caller.
6. Each chart's lookup tables (`OptimizedBasicStrategy`) are built once with the registry; `get_strategy(rules)` returns the selected chart's shared tables. Load errors propagate to the caller.

`double_after_split` also controls whether doubling after a split is allowed in play.

### Lookups

`strategy_loader.rs` exposes two raw lookups on dense tables:

- `pair_code(pair_value, upcard)` returns the pair-chart code. The row is the card value, so ten-value ranks (`10`, `J`, `Q`, `K`) share the `10` row and aces are 11.
- `total_code(total, soft, upcard)` returns the hard- or soft-chart code.

`resolve_action(code, can_double, can_surrender, can_split)` turns a code into an action:

| Code | Action |
| --- | --- |
| `H` | Hit |
| `S` | Stand |
| `Dh` | Double, else hit |
| `Ds` | Double, else stand |
| `Rh` | Surrender, else hit |
| `Rs` | Surrender, else stand |
| `P` | Split, else fall through to the hard or soft chart |
| `Rp` | Surrender, else split, else fall through to the hard or soft chart |

A missing row or cell panics; there are no fallbacks.

## Card counting

`HiLoCounter` (`card_counter.rs`) uses the Hi-Lo system: 2–6 count +1, 7–9 count 0, and 10–A count −1. The tag is derived from `card.value()` (≤ 6 → +1, ≤ 9 → 0, otherwise −1) with no allocation per card.

- **Running count**: the sum over all cards dealt from the current shoe.
- **Decks remaining**: `(deck_count × 52 − cards_dealt) / 52`, floored at 0.5.
- **True count**: running count ÷ decks remaining, floored to an integer (`floor`) when used as a bin key: −0.5 → −1, −1.5 → −2, 0.5 → 0, 1.5 → 1. The true count is used only for statistics binning and the betting spread; play decisions never read it.

Every dealt card is counted as soon as it's dealt, including the dealer's hole card. The true count used for a round is the one before the deal.

## Statistics

### Per-round accounting

After each round, `BlackjackGame::update_stats()`:

- increments `total_hands` (one per round, however many split hands it had);
- adds `net_win` to `net_winnings`;
- adds `net_win²` to `sum_squared_net_win`;
- adds each hand's outcome to wins, losses, pushes, or blackjacks (blackjacks also count as wins);
- updates the same fields in `true_count_stats` for the round's true count;
- adds `net_win × calculate_bet_size(true_count)` to that bin's `total_returns` (`calculate_bet_size()` in `src-core/src/betting.rs`).

It computes no derived rates.

Doubles, splits, and surrenders are counted by `PlayerLogic` as they happen.

### Derived values

`finalize_stats()` in `src-core/src/simulator.rs` computes these on read, for every progress update and for the final result, from the raw `PartialStats` (one game, or the sum merged across workers); nothing is derived per round. With n = totalHands:

| Value | Formula |
| --- | --- |
| Win rate | wins ÷ (wins + losses) × 100 (pushes excluded) |
| House edge | −netWinnings ÷ n × 100 |
| Standard deviation | √(sumSquaredNetWin ÷ n − (netWinnings ÷ n)²), in units per round |
| Standard error of house edge | standard deviation ÷ √n × 100 (percent) |
| Bin win rate and bet | bin wins ÷ (bin wins + bin losses) × 100; `bet_amount` = `calculate_bet_size(true_count)` |
| Average win per hand (per true count) | bin netWinnings ÷ bin hands |

Every value is 0 when its denominator is 0.

### Betting spread

The betting returns table applies this spread after the fact. Its single source is `calculate_bet_size()` in `src-core/src/betting.rs`, used for both the bet shown and the returns. Every round is played with a 1-unit bet, and its `net_win` is multiplied by the bet for that true count:

| True count | Bet (units) |
| --- | --- |
| ≤ −3 | 0 |
| −2 to 0 | 0.5 |
| 1 to 4 | true count |
| ≥ 5 | 8 |

`summarize_betting_returns()` in `src-core/src/betting.rs` builds the table. Total returns and the average cover all true counts; the average is per round over all rounds (total returns ÷ total rounds). The table aggregates true counts ≤ −3 and ≥ 9 into one column each.

## UI

`Root.tsx` reads the stored settings strings (keys `blackjack-rules`, `simulation-config` and `batch-count`), hands them to `bootstrap`, and renders `App` with the result. The backend parses and sanitizes them (`load_rules`, `load_simulation_config`, `load_batch_count` in `src-core/src/settings.rs`); the UI writes the current values back to `localStorage` on every change (`useLocalStorage`).

`App.tsx` holds the state: rules, shoe count and batch count, the running flag, progress, live stats, the final report, timing, the worker count, and the notification `Snackbar`. At run start `App` captures a `RunSettings` snapshot, stores it with the final report, and passes it to `SimulationResults` for the JSON export. Rule and run-size controls are disabled while running.

The run size is entered in whole batches of 1,048,576 shoes (`SHOES_PER_BATCH` in `settings.rs`) on a GPU and in shoes on worker threads; the two counts are stored separately. `App` converts batches to a shoe count, which is what `run_simulation` and the export receive. The entry unit does not affect how the GPU run is split into dispatches. Until `gpu_name` has answered, neither field is shown and **Start Simulation** is disabled.

| Component | Role |
| --- | --- |
| `RuleConfiguration` | Rule controls; limits penetration (labeled "Decks Left at Reshuffle") to the backend's `validPenetrations` for the deck count |
| `StrategyStatus` | Shows which chart `strategy_info` selects |
| `BatchConfiguration` | On a GPU: batch count through `clamp_batch_count` (1 to 100,000) and the total shoes, updated on every edit |
| `SimulationConfiguration` | On worker threads: shoe count through `clamp_shoe_count` (1 to 100,000,000) |
| `CountField` | Shared by both: a whole number as free text, committed on blur or Enter, with the message "Enter a whole number from 1 to <max>" when invalid |
| `SimulationProgress` | Progress bar plus live stats (hands, shoes, win rate, net) and `GPU processing on <name>` or `Multi-threaded processing on N workers` |
| `PerformanceStats` | Duration, hands per second, and the GPU (`GPU` tile) or number of workers (`Workers` tile) |
| `SimulationResults` | `Overview`, `Hand Outcomes`, `Player Actions`, and `Card Counting` tabs; "Strategy Used" from the report; JSON export |
| `TrueCountWinRates` | Average win per hand by true count from the report's `trueCountChart` (lazy-loaded Recharts chart; bins with fewer than 10 hands omitted; `Count Range` shows the smallest to largest plotted true count; bins outside the display range are listed even when nothing is plotted) |
| `BettingReturns` | The report's `bettingSummary`: bet size and total returns per true count, with aggregated `≤ -3` and `≥ 9` tail columns; totals and the per-round average over all true counts |

The caption under **Simulation Control** reads `GPU simulation using <name>`, or `Multi-threaded simulation using N workers` with N from `effective_worker_count` if there is no GPU.

### Export

**Export JSON** calls `export_results` with the run's rules, shoe count and statistics. The backend builds the document (`build_export_json`: `exportDate`, `strategy`, `rules`, `simulationConfig`, `results`, two-space indent, numbers printed as JavaScript would), asks for a location with a native save dialog (default name `blackjack-simulation-<date>.json`), and writes the file. The UI shows "Results exported successfully" once it is written and nothing if the dialog is canceled.

`main.tsx` wraps the app in an MUI `ThemeProvider` and a `react-error-boundary` `ErrorBoundary` that renders `ErrorFallback`, whose "Try Again" clears the storage keys before resetting; `Root` then starts again from the defaults.

Typography uses the system font stack (no web fonts).
