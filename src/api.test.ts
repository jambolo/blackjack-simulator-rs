// Verifies the api module's side of the wire protocol: that each helper
// invokes the right Tauri command with the right argument shape, and passes
// the backend's response through untouched. Uses Tauri's official IPC mocks,
// so no backend is needed. The Rust side of the same contract is pinned down
// in `src-tauri/src/main.rs`'s tests.

import { clearMocks, mockIPC } from '@tauri-apps/api/mocks';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { api } from './api';
import { BOOTSTRAP, DEFAULT_RULES, FULL_REPORT, FULL_STATS } from './test-fixtures';

afterEach(() => {
  clearMocks();
});

type Call = { cmd: string; args: Record<string, unknown> };

/** Record every command and answer it with `respond`. */
function record(respond: (cmd: string, args: Record<string, unknown>) => unknown): Call[] {
  const calls: Call[] = [];
  mockIPC((cmd, payload) => {
    const args = (payload ?? {}) as Record<string, unknown>;
    calls.push({ cmd, args });
    return respond(cmd, args);
  });
  return calls;
}

/** Send a progress event through the channel handed to `run_simulation`. */
function emit(channel: unknown, index: number, message: unknown): void {
  const id = (channel as { id: number }).id;
  const internals = (window as unknown as { __TAURI_INTERNALS__: { runCallback(id: number, data: unknown): void } })
    .__TAURI_INTERNALS__;
  internals.runCallback(id, { message, index });
}

describe('api', () => {
  it('bootstrap passes the stored settings text', async () => {
    const calls = record(() => BOOTSTRAP);
    await expect(api.bootstrap('{"deckCount":1}', null, '5')).resolves.toEqual(BOOTSTRAP);
    expect(calls).toEqual([
      { cmd: 'bootstrap', args: { storedRules: '{"deckCount":1}', storedSimulationConfig: null, storedBatchCount: '5' } },
    ]);
  });

  it('strategyInfo invokes strategy_info with the rules', async () => {
    const info = { name: 'Basic Strategy - 4-8 decks, H17, DAS, NS', summary: '4-8 decks, H17, DAS, NS' };
    const calls = record(() => info);
    await expect(api.strategyInfo(DEFAULT_RULES)).resolves.toEqual(info);
    expect(calls).toEqual([{ cmd: 'strategy_info', args: { rules: DEFAULT_RULES } }]);
  });

  it('strategyInfo rejects with an Error carrying the backend message', async () => {
    record(() => {
      throw 'No strategy chart for 3 decks, H17, DAS, NS';
    });
    await expect(api.strategyInfo(DEFAULT_RULES)).rejects.toThrow('No strategy chart for 3 decks, H17, DAS, NS');
  });

  it('clampShoeCount and effectiveWorkerCount pass their number', async () => {
    const calls = record((cmd) => (cmd === 'clamp_shoe_count' ? 1 : 8));
    await expect(api.clampShoeCount(0)).resolves.toBe(1);
    await expect(api.effectiveWorkerCount(500)).resolves.toBe(8);
    expect(calls).toEqual([
      { cmd: 'clamp_shoe_count', args: { value: 0 } },
      { cmd: 'effective_worker_count', args: { shoeCount: 500 } },
    ]);
  });

  it.each(['Test GPU', null])('gpuName resolves to %s', async (name) => {
    const calls = record(() => name);
    await expect(api.gpuName()).resolves.toBe(name);
    expect(calls).toEqual([{ cmd: 'gpu_name', args: {} }]);
  });

  it('clampBatchCount passes its number', async () => {
    const calls = record(() => 100000);
    await expect(api.clampBatchCount(500000)).resolves.toBe(100000);
    expect(calls).toEqual([{ cmd: 'clamp_batch_count', args: { value: 500000 } }]);
  });

  it('exportResults passes the run settings and statistics', async () => {
    const calls = record(() => true);
    await expect(api.exportResults(DEFAULT_RULES, { shoeCount: 500 }, FULL_STATS)).resolves.toBe(true);
    expect(calls).toEqual([
      { cmd: 'export_results', args: { rules: DEFAULT_RULES, simulationConfig: { shoeCount: 500 }, results: FULL_STATS } },
    ]);
  });

  describe('runSimulation', () => {
    it('invokes run_simulation and resolves with the report', async () => {
      const calls = record(() => FULL_REPORT);
      const onProgress = vi.fn();
      await expect(api.runSimulation(DEFAULT_RULES, 500, onProgress)).resolves.toEqual(FULL_REPORT);
      expect(calls).toHaveLength(1);
      expect(calls[0].cmd).toBe('run_simulation');
      expect(calls[0].args.rules).toEqual(DEFAULT_RULES);
      expect(calls[0].args.shoeCount).toBe(500);
      expect(typeof calls[0].args.runId).toBe('number');
      // The final stats are always reported, even if the backend's last event got lost.
      expect(onProgress).toHaveBeenCalledTimes(1);
      expect(onProgress).toHaveBeenCalledWith(100, FULL_STATS);
    });

    it('forwards progress events in order and reports 100 only once', async () => {
      record((_, args) => {
        emit(args.onProgress, 0, { progress: 42, stats: FULL_STATS });
        emit(args.onProgress, 1, { progress: 100, stats: FULL_STATS });
        return FULL_REPORT;
      });
      const onProgress = vi.fn();
      await api.runSimulation(DEFAULT_RULES, 500, onProgress);
      expect(onProgress.mock.calls.map((call) => call[0])).toEqual([42, 100]);
    });

    it('uses a new run id for every run', async () => {
      const calls = record(() => FULL_REPORT);
      await api.runSimulation(DEFAULT_RULES, 1);
      await api.runSimulation(DEFAULT_RULES, 1);
      expect(calls[0].args.runId).not.toBe(calls[1].args.runId);
    });

    it('rejects with an AbortError without invoking when already aborted', async () => {
      const calls = record(() => FULL_REPORT);
      const controller = new AbortController();
      controller.abort();
      await expect(api.runSimulation(DEFAULT_RULES, 500, undefined, controller.signal)).rejects.toMatchObject({
        name: 'AbortError',
      });
      expect(calls).toEqual([]);
    });

    it('stops the run on abort and rejects with the backend AbortError', async () => {
      const controller = new AbortController();
      let rejectRun: (reason: unknown) => void = () => {};
      const calls = record((cmd) => {
        if (cmd === 'stop_simulation') {
          rejectRun({ name: 'AbortError', message: 'Simulation aborted' });
          return null;
        }
        return new Promise((_, reject) => {
          rejectRun = reject;
        });
      });
      const run = api.runSimulation(DEFAULT_RULES, 500, undefined, controller.signal);
      await Promise.resolve();
      controller.abort();
      await expect(run).rejects.toMatchObject({ name: 'AbortError', message: 'Simulation aborted' });
      expect(calls[1]).toEqual({ cmd: 'stop_simulation', args: { runId: calls[0].args.runId } });
    });

    it('turns backend failures into Errors of the matching kind', async () => {
      record(() => {
        throw { name: 'RangeError', message: 'targetShoes must be a positive integer, got 0' };
      });
      const range = await api.runSimulation(DEFAULT_RULES, 0).catch((error: unknown) => error);
      expect(range).toBeInstanceOf(RangeError);
      expect((range as Error).message).toBe('targetShoes must be a positive integer, got 0');

      clearMocks();
      record(() => {
        throw { name: 'Error', message: 'Worker 0 error: boom' };
      });
      const failure = await api.runSimulation(DEFAULT_RULES, 5).catch((error: unknown) => error);
      expect(failure).toBeInstanceOf(Error);
      expect((failure as Error).message).toBe('Worker 0 error: boom');
    });
  });
});
