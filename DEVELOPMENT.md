# Development Guide

This guide is for contributors. For what the app does, see [README.md](README.md). For how the simulator works internally, see [docs/DESIGN.md](docs/DESIGN.md).

## Prerequisites

- Rust (stable, edition 2024)
- Node.js (a current LTS release)
- pnpm 10 (pinned in `package.json` via `packageManager`; `corepack enable` will pick it up)
- The [Tauri system dependencies](https://tauri.app/start/prerequisites/) for your platform (on Linux: WebKitGTK 4.1 and friends, as listed in `.github/workflows/ci.yml`)

Use pnpm, not npm or yarn. The lockfile is `pnpm-lock.yaml`.

## Building

| Command | What it does |
| --- | --- |
| `pnpm install` | Install front-end dependencies |
| `pnpm tauri dev` | Run the app with hot reload (starts Vite at <http://localhost:5173> and the Rust shell) |
| `pnpm tauri build` | Build the release app and installers |
| `pnpm run build` | Type-check, then build the UI into `dist/` |
| `pnpm run lint` | Run ESLint |
| `pnpm run typecheck` | Type-check with `tsc --noEmit` |
| `pnpm run format` / `format:check` | Prettier |
| `cargo build --workspace` | Build the core and the shell |
| `cargo fmt --all` | Format Rust |
| `cargo clippy --workspace --all-targets --all-features -- -D warnings` | Lint Rust |

`tauri::generate_context!` embeds `dist/` at compile time, so run `pnpm run build` before any `cargo` command that compiles `src-tauri`. A plain `cargo build` produces a binary that loads the dev server URL; `pnpm tauri build` (or `--features tauri/custom-protocol`) embeds the UI.

Vendor code is split into `react`, `mui` and `recharts` chunks via `build.rolldownOptions.output.codeSplitting` in `vite.config.ts`, and the build emits no chunk-size warning. A new warning is a regression.

## Testing

| Command | What it runs |
| --- | --- |
| `cargo test --workspace` | Core unit tests, the seeded and GPU reference tests, and the shell's protocol tests |
| `cargo test -p blackjack-simulator-rs-core` | Core only (no Tauri system dependencies needed) |
| `pnpm test` | UI tests (Vitest, jsdom, `@testing-library/react`) |

Rust tests live in a `#[cfg(test)] mod tests` at the bottom of each module. UI tests are colocated as `src/**/*.test.{ts,tsx}`. Vitest globals are off, so import `describe`, `it`, `expect` and the rest explicitly from `'vitest'`. Call `cleanup()` in `afterEach` when a file renders more than once.

Before opening a PR:

1. `cargo fmt --all --check` and the clippy command above pass.
2. `cargo test --workspace` passes.
3. `pnpm run lint`, `pnpm run format:check`, `pnpm test` and `pnpm run build` pass.
4. Run a simulation in the app (100,000 shoes, default rules) and check that the house edge lands around 0.4–0.7%. Then change the rules you touched and check that the edge moves in the expected direction.

CI (`.github/workflows/ci.yml`) builds and tests on Linux, Windows and macOS for pushes to `master`, `develop` and `release/**` and for pull requests; pull requests also run the format and lint checks.

#### Writing deterministic tests

- `create_seeded_rng(seed)` in `src-core/src/rng.rs` returns a seeded `Rng` (mulberry32, floats in [0, 1)). It produces the same sequence as the TypeScript original.
- `Deck::with_rng(deck_count, rng)` shuffles with that RNG. `Deck::new` uses an unseeded one.
- `deck.load_cards(&cards)` makes `deal()` return `cards[0]`, `cards[1]`, ... in order.
- `BlackjackGame::with_rng(rules, rng)` or `BlackjackGame::with_deck(rules, deck)` injects either one; `game.deck_mut()` reaches the shoe afterwards.
- A shoe is counted and reset after a round that leaves fewer than `floor(penetration * 52)` cards. A loaded script shorter than that is replaced by a fresh shoe before the first deal. A script that runs out mid-round triggers a mid-round reshuffle instead of an error. `play_shoes(&mut game, n, ..)` plays exactly n complete shoes.

#### The seeded reference

`src-core/tests/seeded_reference.rs` replays eight seeded runs and compares every statistic with `tests/fixtures/seeded-reference.json`, which was recorded from the TypeScript simulator. It pins the port to the original's behavior. If it fails, the game logic changed; regenerate the fixture only for an intended rule change.

`cargo run --release -p blackjack-simulator-rs-core --example seeded -- <seed> <shoes> ['<rules JSON>']` prints the statistics of one seeded run.

#### The GPU reference

`src-core/tests/gpu_reference.rs` replays the shader's cards through `BlackjackGame` and requires identical statistics under every rule combination. It runs on every adapter and graphics API of the machine, software renderers included, and checks nothing if there is none. On Linux without a GPU, install `mesa-vulkan-drivers` (as CI does). A change to the game logic must be made in both the Rust engine and `gpu_simulator.wgsl`.

`cargo run --release -p blackjack-simulator-rs-core --example gpu -- <shoes> ['<rules JSON>']` times a run on every adapter and on the CPU threads.

#### No backend in UI tests

UI tests never reach Rust. Component tests mock `@/api` with `vi.mock`; `src/api.test.ts` uses Tauri's `mockIPC` to check command names and argument shapes. Shared values are in `src/test-fixtures.ts`.

### Debugging the simulation

- `BlackjackGame::play_hand()` plays one round and returns a `&GameResult`. It can be driven directly from a test or example.
- `HiLoCounter::state()` returns the running count, cards dealt, decks remaining, and true count.
- To debug on one thread, call `simulator::run_simulation(&rules, target_shoes, on_progress, &abort)` instead of `run_simulation_multi_threaded()`.
- The webview's developer tools are available in `pnpm tauri dev` (right-click, Inspect).

## Packaging and releases

`pnpm tauri build` writes installers under `target/release/bundle/`. No distribution pipeline is configured.

The version lives in four places that must agree: `package.json`, `src-core/Cargo.toml`, `src-tauri/Cargo.toml` and `src-tauri/tauri.conf.json` (plus `Cargo.lock`). CD (`.github/workflows/cd.yml`) runs when `package.json` changes on `master`: it builds, tests, tags `v<version>` if the tag is new, and merges `master` back into `develop`.

## Architecture

```text
src-core/                    Compute core (Rust, no UI or Tauri dependency)
├── strategies/              Basic strategy charts (JSON, embedded at compile time)
├── examples/seeded.rs       Prints the statistics of a seeded run
├── examples/gpu.rs          Times a run on every GPU and on the CPU
├── tests/                   Seeded and GPU reference tests and the fixture
└── src/
    ├── types.rs             Rules, stats, and card types; defaults
    ├── blackjack_engine.rs  Deck and hand arithmetic
    ├── dealer_logic.rs      Dealer play
    ├── player_logic.rs      Player play (strategy lookups)
    ├── card_counter.rs      Hi-Lo counter
    ├── betting.rs           Bet spread and betting-returns summary
    ├── true_count_chart.rs  Chart data for average win by true count
    ├── simulator.rs         BlackjackGame (one round at a time) and single-threaded runner
    ├── backend.rs           Runs on the GPU, or on worker threads without one
    ├── gpu_simulator.rs     GPU setup, batches, and reading the counters
    ├── gpu_simulator.wgsl   Compute shader that plays the shoes
    ├── multi_threaded_simulator.rs  Worker threads and stats merging
    ├── rng.rs               Seeded and unseeded RNG
    ├── settings.rs          Sanitizing of stored settings; shoe-count clamp
    ├── strategy_loader.rs   Strategy lookup tables and action resolution
    ├── strategy_registry.rs Embeds strategy JSON and selects by rules
    ├── report.rs            What the UI shows for a finished run
    ├── export.rs            JSON export document
    └── error.rs             SimulationError
src-tauri/                   Tauri shell (Rust)
└── src/main.rs              Commands, protocol types, run registry
src/                         UI (TypeScript, React, MUI)
├── main.tsx                 React root, MUI theme, error boundary
├── Root.tsx                 Loads sanitized settings from the backend, then shows App
├── App.tsx                  Top-level state and simulation control
├── ErrorFallback.tsx        Error-boundary screen; "Try Again" clears stored settings
├── api.ts                   The only module that talks to the backend
├── types.ts                 Mirror of the backend's JSON shapes
├── storage.ts               localStorage keys
├── theme.ts                 MUI theme
├── components/              UI components (MUI)
└── hooks/use-local-storage.ts
```

There are three layers:

1. **Compute core** (`src-core`): plays blackjack, accumulates and derives statistics, sanitizes settings, selects strategy charts, and builds everything the UI displays. It knows nothing about Tauri.
2. **Shell** (`src-tauri`): owns the window and exposes the core as commands. It holds no logic beyond translating to the JSON protocol and tracking the abort flag of each run.
3. **UI** (`src`): collects rules and the shoe count, starts and stops runs, and displays results. It holds no application logic; anything computed comes from a command.

[docs/DESIGN.md](docs/DESIGN.md) covers the game loop, statistics, and data flow in detail.

## Conventions

### Rust

- `cargo fmt` defaults and clippy with `-D warnings`. No `unsafe`, no `#[allow]`.
- Non-test core code does not `unwrap`/`expect`; fallible paths return `Result`. A strategy lookup with no cell panics by design and a worker turns the panic into a `Worker <id> error`.
- Keep `src-core` free of Tauri and UI dependencies, and keep `src-tauri` free of logic.
- `play_hand()` runs hundreds of millions of times in a long run. Avoid allocations and map lookups in the per-round path (hands use the fixed-capacity `Cards`, true-count bins are a dense array).
- Types sent to the UI serialize as camelCase. Floats that JavaScript would print as integers use `types::js_number`.

### TypeScript

- `tsconfig.json` has `"strict": true`; ESLint uses the typescript-eslint and react-hooks recommended presets with only `react-hooks/set-state-in-effect` and `preserve-caught-error` disabled; do not add `any`, unused code, or `eslint-disable`/`@ts-ignore` comments.
- Only `src/api.ts` imports `@tauri-apps/api`. Change `src/types.ts` together with the Rust type it mirrors and the protocol tests in `src-tauri/src/main.rs`.
- Import across directories with the `@/` alias (for example `@/types`).
- React function components with named exports (`export function RuleConfiguration`). `App` is the only default export.
- Style with MUI components and the `sx` prop. There is no Tailwind or CSS-in-JS beyond Emotion (used by MUI). Global CSS is limited to `src/index.css` and `src/main.css`.
- Icons come from `@mui/icons-material` or `@phosphor-icons/react`.
- Charts use Recharts. Load heavy chart components with `React.lazy` (see `SimulationResults`).

### Statistics

- `net_winnings` is measured in initial-bet units.
- `total_hands` counts rounds, not split hands. Win/loss/push counts are per hand, including split hands.
- Win rate excludes pushes.
- Standard deviation is computed from `sum_squared_net_win` (Σ netWin² per round) and `net_winnings`; it is per round, in units.
- Derived values (win rate, house edge, standard deviation, house-edge standard error, per-bin win rate and bet) are computed on read by `finalize_stats()` in `src-core/src/simulator.rs`, never per round.

### Git and pull requests

- Work on `develop`; `master` holds releases. Keep PRs small and focused.
- Describe what changed and how you validated it, including simulation results if you changed game logic.
- Don't commit `dist/`, `target/` or `node_modules/`.

## Common tasks

### Add a rule option

1. Add the field to `BlackjackRules` and `DEFAULT_RULES` in `src-core/src/types.rs`, and to `BlackjackRules` in `src/types.ts`. If it constrains penetration, update `valid_penetrations`.
2. Read it in `sanitize_rules` (`src-core/src/settings.rs`) and add a test there. A field with restricted values needs an explicit check.
3. Add a control in `src/components/RuleConfiguration.tsx`.
4. Implement it in `DealerLogic`, `PlayerLogic`, or `BlackjackGame::calculate_results`, and in `gpu_simulator.wgsl` (with a flag in `build_params`). Add it to `all_rules()` in `tests/gpu_reference.rs`.
5. If the rule changes basic strategy, add a `meta` field and charts for every combination (next section), and extend `matches()` and `ui_rule_combinations()` in `strategy_registry.rs`.

### Add a strategy

1. Add a JSON chart to `src-core/strategies/` in the format described in [docs/DESIGN.md](docs/DESIGN.md#strategy-files).
2. Define hard totals 5–21, soft totals 13–21, and pairs `2`–`10` and `A`, each for all ten upcards (`2`–`10`, `A`), using only `H`, `S`, `P`, `Dh`, `Ds`, `Rh`, `Rs`, `Rp` (`P` and `Rp` only in pair rows). `validate_strategy_file()` checks every chart when the registry loads; a defect is an error for every caller.
3. Name the file `<1D|2D|6D>_<H17|S17>_<DAS|NDAS>_<LS|NS><-american|_ENHC>.json`. Its `meta` must agree with the name (tested).
4. Add it to `STRATEGY_SOURCES` in `src-core/src/strategy_registry.rs`. Selection is by `meta`; loading fails if any UI rule combination matches zero or several charts.
5. Select matching rules in the app and check that **Active Strategy** shows it.

### Change the betting spread

The spread is defined in one place: `calculate_bet_size()` in `src-core/src/betting.rs`, used for both the bet size shown in the table and the bet used to compute returns. Also update the legend in `src/components/BettingReturns.tsx`.

### Add a command

1. Put the logic and its tests in `src-core`.
2. Add a thin `#[tauri::command]` in `src-tauri/src/main.rs`, register it in `generate_handler!`, and pin its JSON shape in the tests there.
3. Add the wrapper to `src/api.ts` (with a `mockIPC` test in `src/api.test.ts`) and any types to `src/types.ts`.
