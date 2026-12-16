// The single door between the UI and the Rust backend.
//
// Every backend interaction goes through this module: nothing else in the
// front end imports from `@tauri-apps/api` directly. That keeps the Rust<->JS
// boundary in one place, so if the protocol changes there is exactly one file
// to update.

import { Channel, invoke } from '@tauri-apps/api/core';
import type { BlackjackRules, Bootstrap, SimulationConfig, SimulationReport, SimulationStats, StrategyInfo } from './types';

interface ProgressEvent {
  progress: number;
  stats: SimulationStats;
}

let nextRunId = 1;

function abortError(): DOMException {
  return new DOMException('Simulation aborted', 'AbortError');
}

// Turns a rejected command payload ({ name, message } or a string) into an Error.
function toError(payload: unknown): Error {
  if (payload instanceof Error) return payload;
  if (typeof payload === 'object' && payload !== null) {
    const { name, message } = payload as { name?: unknown; message?: unknown };
    const text = typeof message === 'string' ? message : JSON.stringify(payload);
    if (name === 'AbortError') return new DOMException(text, 'AbortError');
    if (name === 'RangeError') return new RangeError(text);
    return new Error(text);
  }
  return new Error(String(payload));
}

export const api = {
  /** Sanitize the stored settings text and fetch defaults and option lists. */
  bootstrap(
    storedRules: string | null,
    storedSimulationConfig: string | null,
    storedBatchCount: string | null,
  ): Promise<Bootstrap> {
    return invoke<Bootstrap>('bootstrap', { storedRules, storedSimulationConfig, storedBatchCount });
  },

  /** Name and summary of the strategy chart the rules select. Rejects with the reason if none does. */
  async strategyInfo(rules: BlackjackRules): Promise<StrategyInfo> {
    try {
      return await invoke<StrategyInfo>('strategy_info', { rules });
    } catch (error) {
      throw toError(error);
    }
  },

  /** Round and clamp a shoe count to the allowed range. */
  clampShoeCount(value: number): Promise<number> {
    return invoke<number>('clamp_shoe_count', { value });
  },

  /** Round and clamp a batch count to the allowed range. */
  clampBatchCount(value: number): Promise<number> {
    return invoke<number>('clamp_batch_count', { value });
  },

  /** Number of workers a run of this many shoes uses. */
  effectiveWorkerCount(shoeCount: number): Promise<number> {
    return invoke<number>('effective_worker_count', { shoeCount });
  },

  /** Name of the GPU runs use, or null if they use CPU threads. The first call sets the GPU up. */
  gpuName(): Promise<string | null> {
    return invoke<string | null>('gpu_name');
  },

  /**
   * Run a simulation. Live stats arrive through `onProgress` (100 with the final stats last);
   * aborting the signal stops the run and rejects with an `AbortError`.
   */
  async runSimulation(
    rules: BlackjackRules,
    shoeCount: number,
    onProgress?: (progress: number, stats: SimulationStats) => void,
    abortSignal?: AbortSignal,
  ): Promise<SimulationReport> {
    if (abortSignal?.aborted) throw abortError();

    const runId = nextRunId++;
    let settled = false;
    let reportedFinal = false;
    const channel = new Channel<ProgressEvent>();
    channel.onmessage = (event) => {
      if (settled) return;
      if (event.progress >= 100) reportedFinal = true;
      onProgress?.(event.progress, event.stats);
    };
    const onAbort = () => {
      invoke('stop_simulation', { runId }).catch(() => {});
    };
    abortSignal?.addEventListener('abort', onAbort, { once: true });

    try {
      const report = await invoke<SimulationReport>('run_simulation', { runId, rules, shoeCount, onProgress: channel });
      if (!reportedFinal) onProgress?.(100, report.stats);
      return report;
    } catch (error) {
      throw toError(error);
    } finally {
      settled = true;
      abortSignal?.removeEventListener('abort', onAbort);
    }
  },

  /** Ask where to save and write the export file. Resolves false if the dialog was cancelled. */
  async exportResults(
    rules: BlackjackRules | null,
    simulationConfig: SimulationConfig | null,
    results: SimulationStats,
  ): Promise<boolean> {
    try {
      return await invoke<boolean>('export_results', { rules, simulationConfig, results });
    } catch (error) {
      throw toError(error);
    }
  },
};
