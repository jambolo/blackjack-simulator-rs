import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, render, screen } from '@testing-library/react';
import { ErrorBoundary } from 'react-error-boundary';
import { Root } from './Root';
import { api } from './api';
import { BOOTSTRAP } from './test-fixtures';

vi.mock('./api', () => ({
  api: {
    bootstrap: vi.fn(),
    strategyInfo: vi.fn(() => new Promise(() => {})),
    effectiveWorkerCount: vi.fn(() => new Promise(() => {})),
    gpuName: vi.fn(() => Promise.resolve(null)),
  },
}));

const mockApi = vi.mocked(api);

beforeEach(() => {
  localStorage.clear();
  vi.clearAllMocks();
});

afterEach(() => cleanup());

describe('Root', () => {
  it('hands the stored settings text to the backend and shows the app', async () => {
    localStorage.setItem('blackjack-rules', '{"deckCount":1,"penetration":2}');
    localStorage.setItem('batch-count', '5');
    mockApi.bootstrap.mockResolvedValue(BOOTSTRAP);
    render(<Root />);
    expect(screen.queryByText('Blackjack Simulation Tool')).toBeNull();
    expect(await screen.findByText('Blackjack Simulation Tool')).toBeTruthy();
    expect(mockApi.bootstrap).toHaveBeenCalledWith('{"deckCount":1,"penetration":2}', null, '5');
  });

  it('writes the sanitised settings back to storage', async () => {
    localStorage.setItem('simulation-config', '{}');
    mockApi.bootstrap.mockResolvedValue(BOOTSTRAP);
    render(<Root />);
    expect(await screen.findByText('Run 100,000 complete shoes using basic strategy')).toBeTruthy();
    expect(JSON.parse(localStorage.getItem('simulation-config')!)).toEqual({ shoeCount: 100000 });
  });

  it('raises a backend failure to the error boundary', async () => {
    vi.spyOn(console, 'error').mockImplementation(() => {});
    mockApi.bootstrap.mockRejectedValue('backend unavailable');
    render(
      <ErrorBoundary fallbackRender={({ error }) => <p>{error instanceof Error ? error.message : String(error)}</p>}>
        <Root />
      </ErrorBoundary>,
    );
    expect(await screen.findByText('backend unavailable')).toBeTruthy();
  });
});
