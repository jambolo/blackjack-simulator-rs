import { afterEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { ThemeProvider } from '@mui/material';
import { appTheme } from '@/theme';
import { DEFAULT_RULES, VALID_PENETRATIONS } from '@/test-fixtures';
import type { BlackjackRules } from '@/types';
import { RuleConfiguration } from './RuleConfiguration';

afterEach(() => cleanup());

const SWITCH_LABELS = [
  'Dealer Hits Soft 17',
  'Double After Split (DAS)',
  'Resplit Aces (RSA)',
  'Hit After Split Aces (HSA)',
  'Late Surrender (LS)',
  'European No Hole Card (ENHC)',
];

function renderIt(
  disabled?: boolean,
  rules: BlackjackRules = DEFAULT_RULES,
  onRulesChange: (rules: BlackjackRules) => void = vi.fn(),
) {
  render(
    <ThemeProvider theme={appTheme}>
      <RuleConfiguration
        rules={rules}
        onRulesChange={onRulesChange}
        defaultRules={DEFAULT_RULES}
        validPenetrations={VALID_PENETRATIONS}
        disabled={disabled}
      />
    </ThemeProvider>,
  );
}

describe('RuleConfiguration', () => {
  it('aligns the header via sx', () => {
    renderIt();
    const header = screen.getByText('Game Rules Configuration').parentElement?.parentElement;
    if (!header) throw new Error('header missing');
    const style = window.getComputedStyle(header);
    expect(style.justifyContent).toBe('space-between');
    expect(style.alignItems).toBe('center');
  });

  it('colours the rule summary text', () => {
    renderIt();
    expect(window.getComputedStyle(screen.getByText(/^Split up to 4 hands/)).color).toBe('rgba(0, 0, 0, 0.6)');
  });

  it('labels the penetration control as decks left at reshuffle', () => {
    renderIt();
    expect(screen.getAllByText('Decks Left at Reshuffle').length).toBeGreaterThan(0);
    expect(screen.queryAllByText('Deck Penetration')).toHaveLength(0);
  });

  it('disables every control when disabled', () => {
    renderIt(true);
    const combos = screen.getAllByRole('combobox');
    expect(combos).toHaveLength(2);
    for (const c of combos) expect(c.getAttribute('aria-disabled')).toBe('true');
    for (const l of SWITCH_LABELS) {
      expect((screen.getByLabelText(l) as HTMLInputElement).disabled).toBe(true);
    }
    expect((screen.getByRole('button', { name: 'Reset to Defaults' }) as HTMLButtonElement).disabled).toBe(true);
  });

  it('enables every control by default', () => {
    renderIt();
    for (const c of screen.getAllByRole('combobox')) expect(c.getAttribute('aria-disabled')).not.toBe('true');
    for (const l of SWITCH_LABELS) {
      expect((screen.getByLabelText(l) as HTMLInputElement).disabled).toBe(false);
    }
    expect((screen.getByRole('button', { name: 'Reset to Defaults' }) as HTMLButtonElement).disabled).toBe(false);
  });

  it('toggles ENHC between american and european peek styles', () => {
    const onRulesChange = vi.fn();
    renderIt(false, DEFAULT_RULES, onRulesChange);
    const enhc = screen.getByLabelText('European No Hole Card (ENHC)') as HTMLInputElement;
    expect(enhc.checked).toBe(false);
    fireEvent.click(enhc);
    expect(onRulesChange).toHaveBeenCalledWith({ ...DEFAULT_RULES, peekStyle: 'european' });
  });

  it('resets to the defaults the backend supplied', () => {
    const onRulesChange = vi.fn();
    renderIt(false, { ...DEFAULT_RULES, deckCount: 1, penetration: 0.5, lateSurrender: true }, onRulesChange);
    fireEvent.click(screen.getByRole('button', { name: 'Reset to Defaults' }));
    expect(onRulesChange).toHaveBeenCalledWith(DEFAULT_RULES);
  });

  it('offers only the penetrations valid for the deck count', () => {
    renderIt(false, { ...DEFAULT_RULES, deckCount: 2, penetration: 1 });
    fireEvent.mouseDown(screen.getAllByRole('combobox')[1]);
    expect(screen.getAllByRole('option').map((option) => option.textContent)).toEqual(['1/2 Deck', '1 Deck']);
  });

  it('moves the penetration into range when the deck count changes', () => {
    const onRulesChange = vi.fn();
    renderIt(false, DEFAULT_RULES, onRulesChange);
    fireEvent.mouseDown(screen.getAllByRole('combobox')[0]);
    fireEvent.click(screen.getByRole('option', { name: 'Single Deck' }));
    expect(onRulesChange).toHaveBeenCalledWith({ ...DEFAULT_RULES, deckCount: 1, penetration: 0.5 });
  });
});
