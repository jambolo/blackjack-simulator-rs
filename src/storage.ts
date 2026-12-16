export const RULES_STORAGE_KEY = 'blackjack-rules';
export const SIMULATION_CONFIG_STORAGE_KEY = 'simulation-config';
export const BATCH_COUNT_STORAGE_KEY = 'batch-count';

/** Raw stored text for a key, or null when absent or storage is unavailable. */
export function readStored(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}
