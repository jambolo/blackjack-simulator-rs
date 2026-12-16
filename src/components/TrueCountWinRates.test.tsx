import { afterEach, describe, expect, it } from 'vitest';
import { cleanup, render, screen } from '@testing-library/react';
import { ThemeProvider } from '@mui/material';
import { appTheme } from '@/theme';
import { EMPTY_CHART } from '@/test-fixtures';
import type { ChartRow, TrueCountChart } from '@/types';
import { TrueCountWinRates } from './TrueCountWinRates';

afterEach(() => cleanup());

function row(trueCount: number, hands: number, netWinnings: number): ChartRow {
  return { trueCount, winRate: 0, hands, netWinnings, avgWinPerHand: netWinnings / hands };
}

function renderIt(chart: TrueCountChart) {
  return render(
    <ThemeProvider theme={appTheme}>
      <TrueCountWinRates chart={chart} />
    </ThemeProvider>,
  );
}

const OUTSIDE = 'Values Outside Display Range (not shown on graph)';

describe('TrueCountWinRates', () => {
  it('shows the real count range, best and worst counts and no out-of-range list', () => {
    const chartData = [row(-2, 20, -1), row(0, 50, 0), row(3, 30, 1)];
    renderIt({
      chartData,
      outOfRangeValues: [],
      totalHands: 100,
      bestCount: { trueCount: 3, avgWinPerHand: 1 / 30, hands: 30 },
      worstCount: { trueCount: -2, avgWinPerHand: -0.05, hands: 20 },
    });
    expect(screen.getByText('-2 to 3')).toBeTruthy();
    expect(screen.getByText('3 (0.0333)')).toBeTruthy();
    expect(screen.getByText('-2 (-0.0500)')).toBeTruthy();
    expect(screen.queryByText(OUTSIDE)).toBeNull();
  });

  it('shows the out-of-range list even when nothing is plotted', () => {
    renderIt({ ...EMPTY_CHART, outOfRangeValues: [row(-1, 20, 10), row(9, 20, 0)] });
    expect(screen.getByText(OUTSIDE)).toBeTruthy();
    expect(screen.getByText(/^TC 9:/)).toBeTruthy();
    expect(screen.getByText('TC -1: 0.5000')).toBeTruthy();
    expect(screen.queryByText('Best Count')).toBeNull();
    expect(screen.getByText('No Data Available')).toBeTruthy();
  });
});
