import { afterEach, describe, expect, it } from 'vitest';
import { cleanup, render, screen } from '@testing-library/react';
import { ThemeProvider } from '@mui/material';
import { appTheme } from '@/theme';
import { PerformanceStats } from './PerformanceStats';

afterEach(() => cleanup());

function renderStats(isMultiThreaded = false, workerCount = 1, gpuName: string | null = null, endTime = 3000) {
  render(
    <ThemeProvider theme={appTheme}>
      <PerformanceStats
        startTime={1000}
        endTime={endTime}
        totalHands={1000}
        isMultiThreaded={isMultiThreaded}
        workerCount={workerCount}
        gpuName={gpuName}
      />
    </ThemeProvider>,
  );
}

describe('PerformanceStats', () => {
  it('renders the duration with fontWeight 700', () => {
    renderStats();
    expect(window.getComputedStyle(screen.getByText('2.0s')).fontWeight).toBe('700');
  });

  it('renders the Duration label in text.secondary colour', () => {
    renderStats();
    expect(window.getComputedStyle(screen.getByText('Duration')).color).toBe('rgba(0, 0, 0, 0.6)');
  });

  it('shows the worker count when multi-threaded', () => {
    renderStats(true, 3);
    expect(screen.getByText('Workers')).toBeTruthy();
    expect(screen.getByText('3')).toBeTruthy();
  });

  it('shows 1 worker when single-threaded', () => {
    renderStats(false, 3);
    expect(screen.getByText('1')).toBeTruthy();
    expect(screen.queryByText('3')).toBeNull();
  });

  it('shows the GPU instead of the worker count', () => {
    renderStats(true, 3, 'Test GPU');
    expect(screen.getByText('GPU')).toBeTruthy();
    expect(screen.getByText('Test GPU')).toBeTruthy();
    expect(screen.queryByText('Workers')).toBeNull();
  });

  it('shows milliseconds for runs shorter than a second', () => {
    renderStats(false, 1, null, 1025);
    expect(screen.getByText('0.025s')).toBeTruthy();
    expect(screen.getByText((40000).toLocaleString())).toBeTruthy();
  });

  it('shows a finite rate for a run within one clock tick', () => {
    renderStats(false, 1, null, 1000);
    expect(screen.getByText('0.001s')).toBeTruthy();
    expect(screen.getByText((1000000).toLocaleString())).toBeTruthy();
  });

  it('does not show CPU Cores', () => {
    renderStats(true, 3);
    expect(screen.queryByText('CPU Cores')).toBeNull();
  });
});
