import { afterEach, describe, expect, it } from 'vitest';
import { cleanup, render, screen } from '@testing-library/react';
import { ThemeProvider } from '@mui/material';
import { appTheme } from '@/theme';
import type { BettingSummary } from '@/types';
import { BettingReturns } from './BettingReturns';

afterEach(() => cleanup());

function renderSummary(summary: BettingSummary) {
  return render(
    <ThemeProvider theme={appTheme}>
      <BettingReturns summary={summary} />
    </ThemeProvider>,
  );
}

function renderWith(totalReturns: number) {
  return renderSummary({
    columns: [{ label: '1', betAmount: 1, hands: 10, totalReturns }],
    totalReturns,
    totalRounds: 10,
    avgReturnPerRound: totalReturns / 10,
  });
}

describe('BettingReturns styling', () => {
  it('renders legend captions as block', () => {
    renderWith(12.5);
    const el = screen.getByText('True Count ≤ -3: Bet = 0 (no play)');
    expect(window.getComputedStyle(el).display).toBe('block');
  });

  it('colors the description text.secondary', () => {
    renderWith(12.5);
    const el = screen.getByText('Simulated betting returns using card counting strategy.');
    expect(window.getComputedStyle(el).color).toBe('rgba(0, 0, 0, 0.6)');
  });

  it('colors positive total returns green', () => {
    renderWith(12.5);
    const el = screen.getByText('+12.50 units');
    expect(window.getComputedStyle(el).color).toBe('rgb(46, 125, 50)');
  });

  it('colors negative total returns red', () => {
    renderWith(-3);
    const el = screen.getByText('-3.00 units');
    expect(window.getComputedStyle(el).color).toBe('rgb(211, 47, 47)');
  });
});

describe('BettingReturns content', () => {
  it('shows the corrected legend caption', () => {
    renderWith(1);
    expect(screen.getByText('True Count 1 to 4: Bet = True Count units')).toBeTruthy();
    expect(screen.queryByText('True Count ≥ 1: Bet = True Count units')).toBeNull();
  });

  it('shows the columns, totals and per-round average of the summary', () => {
    renderSummary({
      columns: [
        { label: '≤ -3', betAmount: 0, hands: 2, totalReturns: -3 },
        { label: '3', betAmount: 3, hands: 1, totalReturns: 3 },
        { label: '≥ 9', betAmount: 8, hands: 2, totalReturns: 24 },
      ],
      totalReturns: 24,
      totalRounds: 5,
      avgReturnPerRound: 4.8,
    });
    expect(screen.getByText('≤ -3')).toBeTruthy();
    expect(screen.getByText('≥ 9')).toBeTruthy();
    expect(screen.getByText('8.0')).toBeTruthy();
    expect(screen.getByText('-3.00')).toBeTruthy();
    expect(screen.getByText('+24.00 units')).toBeTruthy();
    expect(screen.getByText('Avg Return per Round (all rounds)')).toBeTruthy();
    expect(screen.getByText('+4.800 units')).toBeTruthy();
  });

  it('renders empty state without table', () => {
    const { container } = renderSummary({ columns: [], totalReturns: 0, totalRounds: 0, avgReturnPerRound: 0 });
    expect(container.querySelector('table')).toBeNull();
    expect(screen.getByText('No Data Available')).toBeTruthy();
  });
});
