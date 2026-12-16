import { cleanup, render, screen } from '@testing-library/react';
import { ThemeProvider } from '@mui/material';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { api } from '@/api';
import { appTheme } from '@/theme';
import { DEFAULT_RULES } from '@/test-fixtures';
import type { BlackjackRules } from '@/types';
import { StrategyStatus } from './StrategyStatus';

vi.mock('@/api', () => ({ api: { strategyInfo: vi.fn() } }));

const strategyInfo = vi.mocked(api.strategyInfo);

beforeEach(() => vi.clearAllMocks());
afterEach(() => cleanup());

function ui(rules: BlackjackRules) {
  return (
    <ThemeProvider theme={appTheme}>
      <StrategyStatus rules={rules} />
    </ThemeProvider>
  );
}

describe('StrategyStatus', () => {
  it('shows the name and summary of the chart the backend selects', async () => {
    const rules = {
      ...DEFAULT_RULES,
      deckCount: 2 as const,
      dealerHitsSoft17: false,
      doubleAfterSplit: false,
      lateSurrender: true,
    };
    strategyInfo.mockResolvedValue({ name: 'Basic Strategy - 2 decks, S17, NDAS, LS', summary: '2 decks, S17, NDAS, LS' });
    render(ui(rules));
    expect(await screen.findByText('Basic Strategy - 2 decks, S17, NDAS, LS')).toBeTruthy();
    expect(screen.getByText('Rules: 2 decks, S17, NDAS, LS')).toBeTruthy();
    expect(screen.getByText('Loaded')).toBeTruthy();
    expect(strategyInfo).toHaveBeenCalledWith(rules);
  });

  it('asks again when the rules change', async () => {
    strategyInfo.mockResolvedValue({ name: 'Basic Strategy - 4-8 decks, H17, DAS, NS', summary: '4-8 decks, H17, DAS, NS' });
    const { rerender } = render(ui(DEFAULT_RULES));
    expect(await screen.findByText('Rules: 4-8 decks, H17, DAS, NS')).toBeTruthy();
    strategyInfo.mockResolvedValue({ name: 'Basic Strategy - 4-8 decks, H17, DAS, LS', summary: '4-8 decks, H17, DAS, LS' });
    rerender(ui({ ...DEFAULT_RULES, lateSurrender: true }));
    expect(await screen.findByText('Rules: 4-8 decks, H17, DAS, LS')).toBeTruthy();
  });

  it('shows the error when no chart matches', async () => {
    strategyInfo.mockRejectedValue(new Error('No strategy chart for 3 decks, H17, DAS, NS'));
    render(ui(DEFAULT_RULES));
    expect(await screen.findByText('No strategy chart for 3 decks, H17, DAS, NS')).toBeTruthy();
    expect(screen.getByText('Error')).toBeTruthy();
    expect(screen.queryByText('Loaded')).toBeNull();
  });
});
