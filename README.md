# Blackjack Simulator (Native)

A desktop Monte Carlo simulator for blackjack. Pick a set of casino rules, run anywhere from one to 100 million shoes (over a billion on a GPU) of perfect basic-strategy play, and see the resulting house edge, hand outcomes, and how returns change with the Hi-Lo true count.

It is a Rust port of [blackjack-simulator](https://github.com/jambolo/blackjack-simulator): the simulation runs in a Rust core, the window is a [Tauri](https://tauri.app/) app, and only the UI is TypeScript (React). It behaves and looks the same as the original.

Everything runs locally. Simulations run on the GPU (any GPU with Vulkan, Metal, Direct3D 12 or OpenGL compute support), where even 100 million shoes can take only seconds. Without a usable GPU they are spread across up to 8 CPU threads, and a 100,000-shoe run typically finishes in about a second.

## What it does

- Simulates blackjack under configurable rules: deck count, penetration, European no hole card (ENHC), dealer hits/stands on soft 17, double after split, resplit aces, hit split aces, and late surrender.
- Plays every hand with the basic strategy chart that matches the selected rules. Charts cover American/European (ENHC) x 1, 2 and 6 decks x H17/S17 x DAS/no DAS x surrender/no surrender. The charts are from the [Wizard of Odds Blackjack Strategy Calculator](https://wizardofodds.com/games/blackjack/strategy/calculator/).
- Tracks the Hi-Lo running count and true count for every hand.
- Reports house edge, win rate, hand outcomes, player actions, and results broken down by true count.
- Models a simple count-based betting spread and shows the returns it would have produced.
- Exports results as a JSON file.

## Running the app

Requires [Rust](https://rustup.rs/), Node.js, [pnpm](https://pnpm.io/) and the [Tauri system dependencies](https://tauri.app/start/prerequisites/) for your platform.

```bash
pnpm install
pnpm tauri dev
```

`pnpm tauri build` produces an installable app. See [DEVELOPMENT.md](DEVELOPMENT.md) for building and testing.

## Using the app

### 1. Configure the rules

In **Game Rules Configuration**:

| Setting | Options | Meaning |
| --- | --- | --- |
| Number of Decks | 1, 2, 6 | Decks in the shoe |
| Decks Left at Reshuffle | ½ to 2 decks, depending on deck count | How many decks are left undealt when the shoe is reshuffled |
| Dealer Hits Soft 17 | on/off | H17 when on, S17 when off |
| Double After Split (DAS) | on/off | Allow doubling on split hands |
| Resplit Aces (RSA) | on/off | Allow splitting aces again |
| Hit After Split Aces (HSA) | on/off | Allow drawing more than one card to split aces |
| Late Surrender (LS) | on/off | Allow surrendering the first two cards (ENHC off: after the dealer checks for blackjack; ENHC on: before the dealer's second card; a dealer blackjack voids the surrender and takes the full bet) |
| European No Hole Card (ENHC) | on/off | Off: dealer takes a hole card and checks for blackjack before you play. On: no hole card; the dealer's second card comes after you play, and a dealer blackjack takes every bet, including doubles and splits |

Fixed rules: you can split up to 4 hands, double on any first two cards, and blackjack pays 3:2.

**Active Strategy** shows the selected chart's name (decks, H17/S17, DAS/NDAS, LS/NS, plus ENHC for European, all taken from the chart). There is one chart per combination of peek style, deck count, H17/S17, DAS and late surrender (48 charts).

Rules and run size are saved by the app and restored the next time it starts. Invalid or unrecognized saved values fall back to the defaults, and **Try Again** on the error screen clears saved settings. **Reset to Defaults** restores 6 decks, 2 decks left at reshuffle, H17, DAS, no surrender, no ENHC.

### 2. Choose how many shoes to run

Under **Simulation Configuration**, enter:

- **On a GPU**, the number of batches, from 1 to 100,000 (1,000 by default). A batch is 1,048,576 shoes; the total number of shoes is shown as you type.
- **On CPU threads**, the number of shoes, from 1 to 100,000,000. 100,000 shoes is a good starting point.

More shoes give more precise results but take longer. The value is applied when the field loses focus or Enter is pressed; out-of-range values are clamped.

### 3. Run the simulation

Click **Start Simulation**. A progress bar tracks the run; click **Stop** to cancel it. The rule and shoe-count controls are locked while a run is in progress.

### 4. Read the results

When the run finishes, you'll see:

- **Performance Metrics**: run time, hands per second, and the GPU (or number of worker threads) used.
- **Simulation Results**, in four tabs:
  - **Overview**: house edge, net winnings in units (one unit = the initial bet), win rate (excluding pushes), average win per round, standard deviation per round (in units), and the standard error of the house edge. House edge is the player's average loss per round as a percentage of the initial bet.
  - **Hand Outcomes**: wins, losses, pushes, and blackjacks, as percentages of resolved hands (wins + losses + pushes; split hands count separately, blackjacks are included in wins).
  - **Player Actions**: doubles, splits, and surrenders, as percentages of rounds.
  - **Card Counting**: average win per hand at each true count (true counts with fewer than 10 hands are omitted).
- **Betting Returns by True Count**: total returns from a betting spread tied to the true count:

  | True count | Bet (units) |
  | --- | --- |
  | ≤ −3 | 0 (sit out) |
  | −2 to 0 | ½ |
  | 1 to 4 | equal to the true count |
  | ≥ 5 | 8 |

  Total returns and the average cover every true count. True counts ≤ −3 and ≥ 9 are grouped into one column each. The average is per round, over all rounds.

Win rate excludes pushes. Each split hand counts as a separate win, loss, or push.

### 5. Export

Click **Export JSON** and choose where to save the rules and shoe count the run used (not the current settings), the strategy name, and full statistics. **Strategy Used** likewise shows the run's strategy.

## Interpreting results

- For common 6-deck rules, the house edge should land around 0.4–0.7%. Fewer decks, S17, and late surrender lower it.
- The true-count breakdown shows the player's edge rising as the count rises. This is why counters bet more at high counts.
- Results at extreme true counts come from few hands and are noisy.

## Documentation

- [DEVELOPMENT.md](DEVELOPMENT.md): building, testing, packaging, architecture, and conventions for contributors.
- [docs/DESIGN.md](docs/DESIGN.md): how the simulator works.

## License

MIT. See [LICENSE](LICENSE).
