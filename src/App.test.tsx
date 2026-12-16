import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import App from './App';
import { api } from './api';
import { BOOTSTRAP, DEFAULT_RULES, FULL_REPORT, FULL_STATS } from './test-fixtures';

vi.mock('./api', () => ({
  api: {
    strategyInfo: vi.fn(),
    clampShoeCount: vi.fn(),
    clampBatchCount: vi.fn(),
    effectiveWorkerCount: vi.fn(),
    gpuName: vi.fn(),
    runSimulation: vi.fn(),
    exportResults: vi.fn(),
  },
}));

const mockApi = vi.mocked(api);

beforeEach(() => {
  localStorage.clear();
  vi.clearAllMocks();
  mockApi.strategyInfo.mockResolvedValue({ name: 'Basic Strategy - 4-8 decks, H17, DAS, NS', summary: '4-8 decks, H17, DAS, NS' });
  mockApi.effectiveWorkerCount.mockResolvedValue(3);
  mockApi.gpuName.mockResolvedValue(null);
  mockApi.exportResults.mockResolvedValue(true);
});

afterEach(() => cleanup());

// Clicks Start once the backend has reported the processor, which enables it.
async function start() {
  await screen.findByText(/^Run [\d,]+ complete shoes/);
  fireEvent.click(screen.getByText('Start Simulation'));
}

describe('App', () => {
  it('renders the app heading', () => {
    render(<App bootstrap={BOOTSTRAP} />);
    expect(screen.getByText('Blackjack Simulation Tool')).toBeTruthy();
  });

  it('shows the single-threaded caption when threads are unavailable', async () => {
    render(<App bootstrap={{ ...BOOTSTRAP, multiThreaded: false }} />);
    expect(await screen.findByText('Single-threaded simulation (Web Workers unavailable)')).toBeTruthy();
  });

  it('shows the multi-threaded caption with the worker count', async () => {
    render(<App bootstrap={BOOTSTRAP} />);
    expect(await screen.findByText('Multi-threaded simulation using 3 workers')).toBeTruthy();
  });

  it('names the GPU once the backend has found it', async () => {
    mockApi.gpuName.mockResolvedValue('Test GPU');
    render(<App bootstrap={BOOTSTRAP} />);
    expect(screen.getByText('Looking for a GPU...')).toBeTruthy();
    expect(await screen.findByText('GPU simulation using Test GPU')).toBeTruthy();
  });

  it('offers no run size and no start until the processor is known', () => {
    mockApi.gpuName.mockReturnValue(new Promise(() => {}));
    render(<App bootstrap={BOOTSTRAP} />);
    expect((screen.getByText('Start Simulation') as HTMLButtonElement).disabled).toBe(true);
    expect(screen.queryByLabelText(/^Number of (Shoes|Batches)/)).toBeNull();
  });

  it('asks for shoes when there is no GPU', async () => {
    render(<App bootstrap={BOOTSTRAP} />);
    expect(await screen.findByLabelText('Number of Shoes to Simulate')).toBeTruthy();
    expect(screen.queryByLabelText('Number of Batches to Simulate')).toBeNull();
  });

  it('asks for batches on a GPU and stores the count', async () => {
    mockApi.gpuName.mockResolvedValue('Test GPU');
    mockApi.clampBatchCount.mockResolvedValue(3);
    render(<App bootstrap={BOOTSTRAP} />);
    const input = await screen.findByLabelText('Number of Batches to Simulate');
    expect(screen.queryByLabelText('Number of Shoes to Simulate')).toBeNull();
    expect(screen.getByText('Run 1,048,576,000 complete shoes using basic strategy')).toBeTruthy();
    fireEvent.change(input, { target: { value: '3' } });
    fireEvent.blur(input);
    expect(await screen.findByText('Run 3,145,728 complete shoes using basic strategy')).toBeTruthy();
    expect(localStorage.getItem('batch-count')).toBe('3');
    expect(JSON.parse(localStorage.getItem('simulation-config')!)).toEqual({ shoeCount: 100000 });
  });

  it('falls back to the thread caption when the GPU lookup fails', async () => {
    mockApi.gpuName.mockRejectedValue(new Error('boom'));
    render(<App bootstrap={BOOTSTRAP} />);
    expect(await screen.findByText('Multi-threaded simulation using 3 workers')).toBeTruthy();
  });

  it('refreshes the worker count from the backend', async () => {
    mockApi.effectiveWorkerCount.mockResolvedValue(1);
    render(<App bootstrap={BOOTSTRAP} />);
    expect(await screen.findByText('Multi-threaded simulation using 1 worker')).toBeTruthy();
    expect(mockApi.effectiveWorkerCount).toHaveBeenCalledWith(100000);
  });

  it('starts from the settings the backend sanitised and stores them', async () => {
    const rules = { ...DEFAULT_RULES, deckCount: 1 as const, penetration: 0.5 as const };
    render(<App bootstrap={{ ...BOOTSTRAP, rules, simulationConfig: { shoeCount: 250 } }} />);
    expect(await screen.findByText('Run 250 complete shoes using basic strategy')).toBeTruthy();
    expect(JSON.parse(localStorage.getItem('blackjack-rules')!)).toEqual(rules);
    expect(JSON.parse(localStorage.getItem('simulation-config')!)).toEqual({ shoeCount: 250 });
  });
});

describe('App run handling', () => {
  it('shows an error notice when a worker fails', async () => {
    mockApi.runSimulation.mockRejectedValue(new Error('Worker 0 error: boom'));
    render(<App bootstrap={BOOTSTRAP} />);
    await start();
    expect(await screen.findByText('Simulation failed: Worker 0 error: boom')).toBeTruthy();
    expect(await screen.findByText('Start Simulation')).toBeTruthy();
  });

  it('shows the processor of later runs after a GPU failure', async () => {
    mockApi.gpuName.mockResolvedValueOnce('Test GPU');
    mockApi.runSimulation.mockRejectedValue(new Error('GPU error: boom'));
    render(<App bootstrap={BOOTSTRAP} />);
    expect(await screen.findByText('GPU simulation using Test GPU')).toBeTruthy();
    await start();
    expect(await screen.findByText('Simulation failed: GPU error: boom')).toBeTruthy();
    expect(await screen.findByText('Multi-threaded simulation using 3 workers')).toBeTruthy();
  });

  it('runs and exports whole batches on a GPU', async () => {
    mockApi.gpuName.mockResolvedValue('Test GPU');
    mockApi.runSimulation.mockResolvedValue({ ...FULL_REPORT, gpuName: 'Test GPU' });
    render(<App bootstrap={{ ...BOOTSTRAP, batchCount: 2 }} />);
    await start();
    expect(mockApi.runSimulation.mock.calls[0][1]).toBe(2097152);
    fireEvent.click(await screen.findByText('Export JSON'));
    expect(mockApi.exportResults).toHaveBeenCalledWith(DEFAULT_RULES, { shoeCount: 2097152 }, FULL_STATS);
  });

  it('shows the GPU that played the run', async () => {
    mockApi.runSimulation.mockResolvedValue({ ...FULL_REPORT, gpuName: 'Test GPU' });
    render(<App bootstrap={BOOTSTRAP} />);
    await start();
    expect(await screen.findByText('Performance Metrics')).toBeTruthy();
    expect(screen.getByText('Test GPU')).toBeTruthy();
  });

  it('shows no failure notice on abort', async () => {
    mockApi.runSimulation.mockRejectedValue(new DOMException('Simulation aborted', 'AbortError'));
    render(<App bootstrap={BOOTSTRAP} />);
    await start();
    expect(await screen.findByText('Start Simulation')).toBeTruthy();
    expect(screen.queryByText(/^Simulation failed/)).toBeNull();
  });

  it('aborts the run signal on Stop', async () => {
    mockApi.runSimulation.mockReturnValue(new Promise(() => {}));
    render(<App bootstrap={BOOTSTRAP} />);
    await start();
    const signal = mockApi.runSimulation.mock.calls[0][3]!;
    expect(signal.aborted).toBe(false);
    fireEvent.click(await screen.findByText('Stop'));
    expect(signal.aborted).toBe(true);
    expect(await screen.findByText('Simulation stopped')).toBeTruthy();
    expect(screen.getByText('Start Simulation')).toBeTruthy();
  });

  it('shows live stats from progress updates', async () => {
    mockApi.runSimulation.mockImplementation((_rules, _shoes, onProgress) => {
      onProgress?.(42, FULL_STATS);
      return new Promise(() => {});
    });
    render(<App bootstrap={BOOTSTRAP} />);
    await start();
    expect(await screen.findByText('42.00%')).toBeTruthy();
    expect(screen.getByText('Simulation Running...')).toBeTruthy();
    expect(screen.getByText('Multi-threaded processing on 3 workers')).toBeTruthy();
  });

  it('keeps results and export tied to the settings snapshot taken at run start', async () => {
    mockApi.runSimulation.mockResolvedValue(FULL_REPORT);
    render(<App bootstrap={BOOTSTRAP} />);
    await start();
    expect(mockApi.runSimulation.mock.calls[0][0]).toEqual(DEFAULT_RULES);
    expect(mockApi.runSimulation.mock.calls[0][1]).toBe(100000);
    await screen.findByText('Strategy Used:');
    fireEvent.click(screen.getByLabelText('Late Surrender (LS)'));
    expect(screen.getByText('Strategy Used:').parentElement!.textContent).toContain('Basic Strategy - 4-8 decks, H17, DAS, NS');
    fireEvent.click(screen.getByText('Export JSON'));
    expect(mockApi.exportResults).toHaveBeenCalledWith(DEFAULT_RULES, { shoeCount: 100000 }, FULL_STATS);
    expect(await screen.findByText('Results exported successfully')).toBeTruthy();
  });

  it('announces completion with the hand and shoe counts', async () => {
    mockApi.runSimulation.mockResolvedValue(FULL_REPORT);
    render(<App bootstrap={BOOTSTRAP} />);
    await start();
    expect(await screen.findByText('Simulation complete. Played 95 hands across 2 shoes (100,000 requested).')).toBeTruthy();
    expect(screen.getByText('Performance Metrics')).toBeTruthy();
    expect(screen.getByText('Betting Returns by True Count')).toBeTruthy();
  });

  it('locks rule and shoe controls while running', async () => {
    mockApi.runSimulation.mockReturnValue(new Promise(() => {}));
    render(<App bootstrap={BOOTSTRAP} />);
    await start();
    expect((screen.getByLabelText('Number of Shoes to Simulate') as HTMLInputElement).disabled).toBe(true);
    expect((screen.getByLabelText('Late Surrender (LS)') as HTMLInputElement).disabled).toBe(true);
    expect((screen.getByRole('button', { name: 'Reset to Defaults' }) as HTMLButtonElement).disabled).toBe(true);
  });
});
