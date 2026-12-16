// The JSON shapes exchanged with the Rust backend. They mirror the core crate's
// serialized types (`src-core/src/types.rs` and friends); the Rust side owns them.

export type PeekStyle = 'american' | 'european';

export interface BlackjackRules {
  peekStyle: PeekStyle;
  deckCount: 1 | 2 | 6;
  penetration: 0.5 | 1 | 1.5 | 2;
  dealerHitsSoft17: boolean;
  doubleAfterSplit: boolean;
  resplitAces: boolean;
  hitAfterSplitAces: boolean;
  lateSurrender: boolean;
}

export interface SimulationConfig {
  shoeCount: number;
}

export interface RunSettings {
  rules: BlackjackRules;
  simulationConfig: SimulationConfig;
}

export interface TrueCountStats {
  hands: number;
  wins: number;
  losses: number;
  pushes: number;
  blackjacks: number;
  netWinnings: number;
  winRate: number;
  betAmount: number;
  totalReturns: number;
}

export interface SimulationStats {
  totalHands: number;
  totalShoes: number;
  wins: number;
  losses: number;
  pushes: number;
  blackjacks: number;
  surrenders: number;
  doubles: number;
  splits: number;
  netWinnings: number;
  sumSquaredNetWin: number;
  trueCountFrequency: Record<number, number>;
  trueCountStats: Record<number, TrueCountStats>;
  winRate: number;
  houseEdge: number;
  standardDeviation: number;
  houseEdgeStandardError: number;
}

export interface StrategyInfo {
  name: string;
  summary: string;
}

export interface BettingColumn {
  label: string;
  betAmount: number;
  hands: number;
  totalReturns: number;
}

export interface BettingSummary {
  columns: BettingColumn[];
  totalReturns: number;
  totalRounds: number;
  avgReturnPerRound: number;
}

export interface ChartRow {
  trueCount: number;
  winRate: number;
  hands: number;
  netWinnings: number;
  avgWinPerHand: number;
}

export interface CountSummary {
  trueCount: number;
  avgWinPerHand: number;
  hands: number;
}

export interface TrueCountChart {
  chartData: ChartRow[];
  outOfRangeValues: ChartRow[];
  totalHands: number;
  bestCount: CountSummary;
  worstCount: CountSummary;
}

/** A finished run: statistics plus everything derived from them for display. */
export interface SimulationReport {
  stats: SimulationStats;
  strategyName: string;
  bettingSummary: BettingSummary;
  trueCountChart: TrueCountChart;
  /** The GPU that played the run, or null if it ran on CPU threads. */
  gpuName: string | null;
}

/** What the backend hands the UI at start. */
export interface Bootstrap {
  rules: BlackjackRules;
  simulationConfig: SimulationConfig;
  defaultRules: BlackjackRules;
  defaultSimulationConfig: SimulationConfig;
  /** Run size on a GPU, in batches of `shoesPerBatch` shoes. */
  batchCount: number;
  shoesPerBatch: number;
  maxBatchCount: number;
  validPenetrations: Record<number, number[]>;
  multiThreaded: boolean;
  workerCount: number;
}
