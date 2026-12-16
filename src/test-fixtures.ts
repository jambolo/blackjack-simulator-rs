// Shared values for component tests. They mirror what the Rust backend returns.

import type { BlackjackRules, Bootstrap, SimulationConfig, SimulationReport, SimulationStats, TrueCountChart } from './types';

export const DEFAULT_RULES: BlackjackRules = {
  peekStyle: 'american',
  deckCount: 6,
  penetration: 2,
  dealerHitsSoft17: true,
  doubleAfterSplit: true,
  resplitAces: false,
  hitAfterSplitAces: false,
  lateSurrender: false,
};

export const DEFAULT_SIMULATION_CONFIG: SimulationConfig = { shoeCount: 100000 };

export const VALID_PENETRATIONS: Record<number, number[]> = { 1: [0.5], 2: [0.5, 1], 6: [0.5, 1, 1.5, 2] };

export const BOOTSTRAP: Bootstrap = {
  rules: DEFAULT_RULES,
  simulationConfig: DEFAULT_SIMULATION_CONFIG,
  defaultRules: DEFAULT_RULES,
  defaultSimulationConfig: DEFAULT_SIMULATION_CONFIG,
  batchCount: 1000,
  shoesPerBatch: 1048576,
  maxBatchCount: 100000,
  validPenetrations: VALID_PENETRATIONS,
  multiThreaded: true,
  workerCount: 3,
};

export const FULL_STATS: SimulationStats = {
  totalHands: 95,
  totalShoes: 2,
  wins: 40,
  losses: 50,
  pushes: 10,
  blackjacks: 5,
  surrenders: 1,
  doubles: 9,
  splits: 2,
  netWinnings: -150.5,
  sumSquaredNetWin: 120,
  winRate: 44.44,
  houseEdge: 1.2,
  standardDeviation: 1.15,
  houseEdgeStandardError: 0.118,
  trueCountFrequency: {},
  trueCountStats: {},
};

export const EMPTY_CHART: TrueCountChart = {
  chartData: [],
  outOfRangeValues: [],
  totalHands: 0,
  bestCount: { trueCount: 0, avgWinPerHand: 0, hands: 0 },
  worstCount: { trueCount: 0, avgWinPerHand: 0, hands: 0 },
};

export const FULL_REPORT: SimulationReport = {
  stats: FULL_STATS,
  strategyName: 'Basic Strategy - 4-8 decks, H17, DAS, NS',
  bettingSummary: { columns: [], totalReturns: 0, totalRounds: 0, avgReturnPerRound: 0 },
  trueCountChart: EMPTY_CHART,
  gpuName: null,
};
