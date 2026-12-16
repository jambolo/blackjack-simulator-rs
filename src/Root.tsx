import { useEffect, useState } from 'react';
import App from './App';
import { api } from './api';
import { BATCH_COUNT_STORAGE_KEY, RULES_STORAGE_KEY, SIMULATION_CONFIG_STORAGE_KEY, readStored } from './storage';
import type { Bootstrap } from './types';

// Loads the sanitized settings from the backend, then shows the app.
export function Root() {
  const [bootstrap, setBootstrap] = useState<Bootstrap | null>(null);
  const [error, setError] = useState<unknown>(null);

  useEffect(() => {
    let live = true;
    api
      .bootstrap(readStored(RULES_STORAGE_KEY), readStored(SIMULATION_CONFIG_STORAGE_KEY), readStored(BATCH_COUNT_STORAGE_KEY))
      .then(
        (value) => {
          if (live) setBootstrap(value);
        },
        (reason: unknown) => {
          if (live) setError(reason instanceof Error ? reason : new Error(String(reason)));
        },
      );
    return () => {
      live = false;
    };
  }, []);

  if (error) throw error;
  if (!bootstrap) return null;
  return <App bootstrap={bootstrap} />;
}
