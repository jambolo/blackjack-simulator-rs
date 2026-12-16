import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { ThemeProvider } from '@mui/material';
import { appTheme } from '@/theme';
import { api } from '@/api';
import { DEFAULT_RULES, EMPTY_CHART, FULL_STATS } from '@/test-fixtures';
import type { BlackjackRules, SimulationConfig } from '@/types';
import { SimulationResults } from './SimulationResults';

vi.mock('@/api', () => ({ api: { exportResults: vi.fn() } }));

const exportResults = vi.mocked(api.exportResults);

beforeEach(() => vi.clearAllMocks());
afterEach(() => cleanup());

const stats = FULL_STATS;

function renderResults(
  rules?: BlackjackRules,
  simulationConfig?: SimulationConfig,
  onNotify?: (message: string, severity: 'success' | 'info' | 'error') => void,
  strategyName?: string,
) {
  return render(
    <ThemeProvider theme={appTheme}>
      <SimulationResults
        stats={stats}
        strategyName={strategyName}
        trueCountChart={EMPTY_CHART}
        rules={rules}
        simulationConfig={simulationConfig}
        onNotify={onNotify}
      />
    </ThemeProvider>,
  );
}

describe('SimulationResults', () => {
  it('renders no dollar sign on the overview', () => {
    const { container } = renderResults();
    expect(container.textContent).not.toContain('$');
  });

  it('shows net winnings in units', () => {
    renderResults();
    expect(screen.getByText('-150.50 units')).toBeTruthy();
  });

  it('shows standard deviation and standard error rows', () => {
    renderResults();
    expect(screen.getByText('Standard Deviation per Round:')).toBeTruthy();
    expect(screen.getByText('House Edge Standard Error:')).toBeTruthy();
  });

  it('does not colour the win rate green or red', () => {
    renderResults();
    const color = window.getComputedStyle(screen.getByText('44.44%')).color;
    expect(color).not.toBe('rgb(46, 125, 50)');
    expect(color).not.toBe('rgb(211, 47, 47)');
  });

  it('uses resolved hands as the denominator on Hand Outcomes', () => {
    renderResults();
    fireEvent.click(screen.getByRole('tab', { name: 'Hand Outcomes' }));
    expect(screen.getByText('40.00%')).toBeTruthy();
    expect(screen.getByText('50.00%')).toBeTruthy();
    expect(screen.getByText('10.00%')).toBeTruthy();
    expect(screen.getByText(/^Percentages are of 100 resolved hands/)).toBeTruthy();
  });

  it('has no Hit/Stand card on Player Actions', () => {
    renderResults();
    fireEvent.click(screen.getByRole('tab', { name: 'Player Actions' }));
    expect(screen.queryByText('Hit/Stand')).toBeNull();
  });

  it('shows the strategy name of the run', () => {
    renderResults({ ...DEFAULT_RULES, lateSurrender: true }, undefined, undefined, 'Basic Strategy - 4-8 decks, H17, DAS, LS');
    expect(screen.getByText('Strategy Used:').parentElement!.textContent).toContain('Basic Strategy - 4-8 decks, H17, DAS, LS');
  });

  it('exports the props passed in through the backend', async () => {
    exportResults.mockResolvedValue(true);
    const rules = { ...DEFAULT_RULES, lateSurrender: true };
    const onNotify = vi.fn();
    renderResults(rules, { shoeCount: 500 }, onNotify);
    fireEvent.click(screen.getByText('Export JSON'));
    await waitFor(() => expect(onNotify).toHaveBeenCalledWith('Results exported successfully', 'success'));
    expect(exportResults).toHaveBeenCalledWith(rules, { shoeCount: 500 }, stats);
  });

  it('exports null settings when none are passed', async () => {
    exportResults.mockResolvedValue(true);
    renderResults();
    fireEvent.click(screen.getByText('Export JSON'));
    await waitFor(() => expect(exportResults).toHaveBeenCalledWith(null, null, stats));
  });

  it('stays quiet when the save dialog is cancelled', async () => {
    exportResults.mockResolvedValue(false);
    const onNotify = vi.fn();
    renderResults(DEFAULT_RULES, { shoeCount: 500 }, onNotify);
    fireEvent.click(screen.getByText('Export JSON'));
    await waitFor(() => expect(exportResults).toHaveBeenCalled());
    expect(onNotify).not.toHaveBeenCalled();
  });

  it('reports a failed export', async () => {
    exportResults.mockRejectedValue(new Error('disk full'));
    const onNotify = vi.fn();
    renderResults(DEFAULT_RULES, { shoeCount: 500 }, onNotify);
    fireEvent.click(screen.getByText('Export JSON'));
    await waitFor(() => expect(onNotify).toHaveBeenCalledWith('Export failed: disk full', 'error'));
  });

  it('shows the Card Counting tab from the chart data', async () => {
    renderResults();
    fireEvent.click(screen.getByRole('tab', { name: 'Card Counting' }));
    expect(await screen.findByText('Run a simulation to see average win per hand by true count.')).toBeTruthy();
  });

  it('shows Unknown Strategy when no rules are passed', () => {
    renderResults();
    expect(screen.getByText('Strategy Used:').parentElement!.textContent).toContain('Unknown Strategy');
  });
});
