import { afterEach, describe, expect, it } from 'vitest';
import { cleanup, render, screen } from '@testing-library/react';
import { ThemeProvider } from '@mui/material';
import { appTheme } from '@/theme';
import { SimulationProgress } from './SimulationProgress';
import type { SimulationStats } from '@/types';

afterEach(() => cleanup());

function renderProgress(isMultiThreaded: boolean, workerCount: number, gpuName: string | null | undefined = null) {
  render(
    <ThemeProvider theme={appTheme}>
      <SimulationProgress
        progress={10}
        isRunning={true}
        workerCount={workerCount}
        isMultiThreaded={isMultiThreaded}
        gpuName={gpuName}
      />
    </ThemeProvider>,
  );
}

function stats(winRate: number): SimulationStats {
  return {
    totalHands: 100,
    totalShoes: 1,
    wins: 40,
    losses: 50,
    pushes: 10,
    blackjacks: 5,
    surrenders: 0,
    doubles: 0,
    splits: 0,
    netWinnings: 0,
    sumSquaredNetWin: 0,
    winRate,
    houseEdge: 0,
    standardDeviation: 0,
    houseEdgeStandardError: 0,
    trueCountFrequency: {},
    trueCountStats: {},
  };
}

describe('SimulationProgress', () => {
  it('shows plural workers', () => {
    renderProgress(true, 3);
    expect(screen.getByText('Multi-threaded processing on 3 workers')).toBeTruthy();
  });

  it('shows singular worker', () => {
    renderProgress(true, 1);
    expect(screen.getByText('Multi-threaded processing on 1 worker')).toBeTruthy();
  });

  it('shows single-threaded processing', () => {
    renderProgress(false, 1);
    expect(screen.getByText('Single-threaded processing')).toBeTruthy();
  });

  it('names the GPU in use', () => {
    renderProgress(true, 3, 'Test GPU');
    expect(screen.getByText('GPU processing on Test GPU')).toBeTruthy();
    expect(screen.queryByText(/Multi-threaded/)).toBeNull();
  });

  it.each([40, 60])('does not colour win rate %i by threshold', (rate) => {
    render(
      <ThemeProvider theme={appTheme}>
        <SimulationProgress
          progress={10}
          isRunning={true}
          workerCount={1}
          isMultiThreaded={false}
          gpuName={null}
          currentStats={stats(rate)}
        />
      </ThemeProvider>,
    );
    const color = window.getComputedStyle(screen.getByText(`${rate}.00%`)).color;
    expect(color).not.toBe('rgb(46, 125, 50)');
    expect(color).not.toBe('rgb(211, 47, 47)');
    expect(screen.getByText('Win Rate (excl. pushes)')).toBeTruthy();
  });
});
