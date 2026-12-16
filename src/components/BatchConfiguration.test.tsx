import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { api } from '@/api';
import { BatchConfiguration } from './BatchConfiguration';

vi.mock('@/api', () => ({ api: { clampBatchCount: vi.fn() } }));

const clampBatchCount = vi.mocked(api.clampBatchCount);

beforeEach(() => {
  vi.clearAllMocks();
  // Stands in for the backend rule: round, then clamp to 1..100000.
  clampBatchCount.mockImplementation(async (value) => Math.min(100000, Math.max(1, Math.round(value))));
});

afterEach(() => cleanup());

function renderBatches(onChange: (count: number) => void = vi.fn(), disabled = false) {
  const ui = (batchCount: number) => (
    <BatchConfiguration
      batchCount={batchCount}
      shoesPerBatch={1048576}
      maxBatchCount={100000}
      onBatchCountChange={onChange}
      disabled={disabled}
    />
  );
  const result = render(ui(10));
  return { rerenderWith: (batchCount: number) => result.rerender(ui(batchCount)) };
}

function getInput() {
  return screen.getByLabelText('Number of Batches to Simulate') as HTMLInputElement;
}

describe('BatchConfiguration', () => {
  it('shows the batch count and the total shoes with thousands separators', () => {
    renderBatches();
    expect(getInput().value).toBe('10');
    expect(getInput().getAttribute('max')).toBe('100000');
    expect(screen.getByText('Total: 10,485,760 shoes')).toBeTruthy();
    expect(screen.getByText(/^Range: 1 to 100,000 batches of 1,048,576 shoes\./)).toBeTruthy();
  });

  it('updates the total on every edit without committing', () => {
    const cb = vi.fn();
    renderBatches(cb);
    fireEvent.change(getInput(), { target: { value: '2' } });
    expect(screen.getByText('Total: 2,097,152 shoes')).toBeTruthy();
    fireEvent.change(getInput(), { target: { value: '25' } });
    expect(screen.getByText('Total: 26,214,400 shoes')).toBeTruthy();
    expect(cb).not.toHaveBeenCalled();
  });

  it.each(['', '0', '1.5', '100001'])('shows no total for the invalid entry "%s"', (value) => {
    renderBatches();
    fireEvent.change(getInput(), { target: { value } });
    expect(screen.getByText('Total: – shoes')).toBeTruthy();
    expect(screen.getByText('Enter a whole number from 1 to 100,000')).toBeTruthy();
  });

  it('commits the clamped count on blur and shows its total', async () => {
    const cb = vi.fn();
    renderBatches(cb);
    fireEvent.change(getInput(), { target: { value: '500000' } });
    fireEvent.blur(getInput());
    await waitFor(() => expect(cb).toHaveBeenCalledWith(100000));
    expect(getInput().value).toBe('100000');
    expect(screen.getByText('Total: 104,857,600,000 shoes')).toBeTruthy();
  });

  it('restores the count and total when left empty', () => {
    const cb = vi.fn();
    renderBatches(cb);
    fireEvent.change(getInput(), { target: { value: '' } });
    fireEvent.blur(getInput());
    expect(getInput().value).toBe('10');
    expect(screen.getByText('Total: 10,485,760 shoes')).toBeTruthy();
    expect(cb).not.toHaveBeenCalled();
  });

  it('follows the batchCount prop and can be disabled', () => {
    const { rerenderWith } = renderBatches(vi.fn(), true);
    expect(getInput().disabled).toBe(true);
    rerenderWith(3);
    expect(getInput().value).toBe('3');
    expect(screen.getByText('Total: 3,145,728 shoes')).toBeTruthy();
  });
});
