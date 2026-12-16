import { useEffect, useState } from 'react';

// State that is written to localStorage on every change. The initial value comes from the
// backend, which reads and sanitizes the stored text at start.
export function useLocalStorage<T>(key: string, initialValue: T) {
  const [value, setValue] = useState<T>(initialValue);

  useEffect(() => {
    try {
      localStorage.setItem(key, JSON.stringify(value));
    } catch {
      // Ignore storage failures (quota, privacy mode) and keep in-memory state.
    }
  }, [key, value]);

  return [value, setValue] as const;
}
