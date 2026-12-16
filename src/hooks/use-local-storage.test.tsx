import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { act, cleanup, renderHook } from '@testing-library/react';
import { useLocalStorage } from '@/hooks/use-local-storage';

describe('useLocalStorage', () => {
  beforeEach(() => localStorage.clear());
  afterEach(() => cleanup());

  it('starts from the initial value and writes it to storage', () => {
    const { result } = renderHook(() => useLocalStorage('k', { a: 5 }));
    expect(result.current[0]).toEqual({ a: 5 });
    expect(localStorage.getItem('k')).toBe(JSON.stringify({ a: 5 }));
  });

  it('prefers the initial value over stale stored text', () => {
    localStorage.setItem('k', '{"a":99}');
    const { result } = renderHook(() => useLocalStorage('k', { a: 5 }));
    expect(result.current[0]).toEqual({ a: 5 });
    expect(localStorage.getItem('k')).toBe(JSON.stringify({ a: 5 }));
  });

  it('writes updates to storage', () => {
    const { result } = renderHook(() => useLocalStorage('k', { a: 0 }));
    act(() => result.current[1]({ a: 1 }));
    expect(result.current[0]).toEqual({ a: 1 });
    expect(localStorage.getItem('k')).toBe(JSON.stringify({ a: 1 }));
  });
});
