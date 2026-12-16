import { afterEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { ThemeProvider } from '@mui/material';
import { appTheme } from '@/theme';
import { ErrorFallback } from './ErrorFallback';

const renderFallback = (error: unknown, reset: () => void = () => {}) =>
  render(
    <ThemeProvider theme={appTheme}>
      <ErrorFallback error={error} resetErrorBoundary={reset} />
    </ThemeProvider>,
  );

describe('ErrorFallback', () => {
  afterEach(() => cleanup());

  it('renders an Error message', () => {
    renderFallback(new Error('boom'));
    expect(screen.getByText('boom')).toBeTruthy();
  });

  it('renders a string error', () => {
    renderFallback('plain failure');
    expect(screen.getByText('plain failure')).toBeTruthy();
  });

  it('renders an arbitrary object error without throwing', () => {
    expect(() => renderFallback({ code: 42 })).not.toThrow();
    expect(screen.getByText('[object Object]')).toBeTruthy();
  });

  it('calls resetErrorBoundary on Try Again', () => {
    const reset = vi.fn();
    renderFallback(new Error('boom'), reset);
    fireEvent.click(screen.getByRole('button', { name: /Try Again/ }));
    expect(reset).toHaveBeenCalledTimes(1);
  });

  it('clears saved settings before resetting on Try Again', () => {
    localStorage.setItem('blackjack-rules', '{"deckCount":1}');
    localStorage.setItem('simulation-config', '{"shoeCount":5}');
    let seen: Array<string | null> = [];
    const reset = vi.fn(() => {
      seen = [localStorage.getItem('blackjack-rules'), localStorage.getItem('simulation-config')];
    });
    renderFallback(new Error('boom'), reset);
    fireEvent.click(screen.getByRole('button', { name: /Try Again/ }));
    expect(reset).toHaveBeenCalledTimes(1);
    expect(seen).toEqual([null, null]);
  });

  it('styles the Error Details heading with secondary text colour', () => {
    renderFallback(new Error('boom'));
    expect(window.getComputedStyle(screen.getByText('Error Details')).color).toBe('rgba(0, 0, 0, 0.6)');
  });
});
