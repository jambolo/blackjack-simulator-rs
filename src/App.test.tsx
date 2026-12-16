import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import App from './App';
import { api } from './api';
import { BOOTSTRAP, DEFAULT_RULES, FULL_REPORT, FULL_STATS } from './test-fixtures';

vi.mock('./api', () => ({
  api: {
    strategyInfo: vi.fn(),
    clampShoeCount: vi.fn(),
    effectiveWorkerCount: vi.fn(),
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
  mockApi.exportResults.mockResolvedValue(true);
});

afterEach(() => cleanup());

describe('App', () => {
  it('renders the app heading', () => {
    render(<App bootstrap={BOOTSTRAP} />);
    expect(screen.getByText('Blackjack Simulation Tool')).toBeTruthy();
  });

  it('shows the single-threaded caption when threads are unavailable', () => {
    render(<App bootstrap={{ ...BOOTSTRAP, multiThreaded: false }} />);
    expect(screen.getByText('Single-threaded simulation (Web Workers unavailable)')).toBeTruthy();
  });

  it('shows the multi-threaded caption with the worker count', () => {
    render(<App bootstrap={BOOTSTRAP} />);
    expect(screen.getByText('Multi-threaded simulation using 3 workers')).toBeTruthy();
  });

  it('refreshes the worker count from the backend', async () => {
    mockApi.effectiveWorkerCount.mockResolvedValue(1);
    render(<App bootstrap={BOOTSTRAP} />);
    expect(await screen.findByText('Multi-threaded simulation using 1 worker')).toBeTruthy();
    expect(mockApi.effectiveWorkerCount).toHaveBeenCalledWith(100000);
  });

  it('starts from the settings the backend sanitised and stores them', () => {
    const rules = { ...DEFAULT_RULES, deckCount: 1 as const, penetration: 0.5 as const };
    render(<App bootstrap={{ ...BOOTSTRAP, rules, simulationConfig: { shoeCount: 250 } }} />);
    expect(screen.getByText('Run 250 complete shoes using basic strategy')).toBeTruthy();
    expect(JSON.parse(localStorage.getItem('blackjack-rules')!)).toEqual(rules);
    expect(JSON.parse(localStorage.getItem('simulation-config')!)).toEqual({ shoeCount: 250 });
  });
});

describe('App run handling', () => {
  it('shows an error notice when a worker fails', async () => {
    mockApi.runSimulation.mockRejectedValue(new Error('Worker 0 error: boom'));
    render(<App bootstrap={BOOTSTRAP} />);
    fireEvent.click(screen.getByText('Start Simulation'));
    expect(await screen.findByText('Simulation failed: Worker 0 error: boom')).toBeTruthy();
    expect(await screen.findByText('Start Simulation')).toBeTruthy();
  });

  it('shows no failure notice on abort', async () => {
    mockApi.runSimulation.mockRejectedValue(new DOMException('Simulation aborted', 'AbortError'));
    render(<App bootstrap={BOOTSTRAP} />);
    fireEvent.click(screen.getByText('Start Simulation'));
    expect(await screen.findByText('Start Simulation')).toBeTruthy();
    expect(screen.queryByText(/^Simulation failed/)).toBeNull();
  });

  it('aborts the run signal on Stop', async () => {
    mockApi.runSimulation.mockReturnValue(new Promise(() => {}));
    render(<App bootstrap={BOOTSTRAP} />);
    fireEvent.click(screen.getByText('Start Simulation'));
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
    fireEvent.click(screen.getByText('Start Simulation'));
    expect(await screen.findByText('42.00%')).toBeTruthy();
    expect(screen.getByText('Simulation Running...')).toBeTruthy();
    expect(screen.getByText('Multi-threaded processing on 3 workers')).toBeTruthy();
  });

  it('keeps results and export tied to the settings snapshot taken at run start', async () => {
    mockApi.runSimulation.mockResolvedValue(FULL_REPORT);
    render(<App bootstrap={BOOTSTRAP} />);
    fireEvent.click(screen.getByText('Start Simulation'));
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
    fireEvent.click(screen.getByText('Start Simulation'));
    expect(await screen.findByText('Simulation complete. Played 95 hands across 2 shoes (100,000 requested).')).toBeTruthy();
    expect(screen.getByText('Performance Metrics')).toBeTruthy();
    expect(screen.getByText('Betting Returns by True Count')).toBeTruthy();
  });

  it('locks rule and shoe controls while running', () => {
    mockApi.runSimulation.mockReturnValue(new Promise(() => {}));
    render(<App bootstrap={BOOTSTRAP} />);
    fireEvent.click(screen.getByText('Start Simulation'));
    expect((screen.getByLabelText('Number of Shoes to Simulate') as HTMLInputElement).disabled).toBe(true);
    expect((screen.getByLabelText('Late Surrender (LS)') as HTMLInputElement).disabled).toBe(true);
    expect((screen.getByRole('button', { name: 'Reset to Defaults' }) as HTMLButtonElement).disabled).toBe(true);
  });
});
