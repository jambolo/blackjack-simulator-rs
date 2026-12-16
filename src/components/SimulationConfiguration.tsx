import { useEffect, useState } from 'react';
import { Stack, TextField, Typography } from '@mui/material';
import { api } from '@/api';
import type { SimulationConfig } from '@/types';

interface SimulationConfigurationProps {
  simulationConfig: SimulationConfig;
  onSimulationConfigChange: (config: SimulationConfig) => void;
  disabled?: boolean;
}

export function SimulationConfiguration({
  simulationConfig,
  onSimulationConfigChange,
  disabled = false,
}: SimulationConfigurationProps) {
  const [text, setText] = useState(String(simulationConfig.shoeCount));

  useEffect(() => setText(String(simulationConfig.shoeCount)), [simulationConfig.shoeCount]);

  const commit = async () => {
    const t = text.trim();
    const n = Number(t);
    if (t === '' || !Number.isFinite(n)) {
      setText(String(simulationConfig.shoeCount));
      return;
    }
    let c: number;
    try {
      c = await api.clampShoeCount(n);
    } catch {
      setText(String(simulationConfig.shoeCount));
      return;
    }
    setText(String(c));
    if (c !== simulationConfig.shoeCount) {
      onSimulationConfigChange({ ...simulationConfig, shoeCount: c });
    }
  };

  const trimmed = text.trim();
  const valid = /^\d+$/.test(trimmed) && Number(trimmed) >= 1 && Number(trimmed) <= 100000000;

  return (
    <Stack spacing={1.5}>
      <TextField
        id="shoe-count"
        label="Number of Shoes to Simulate"
        type="number"
        slotProps={{ htmlInput: { min: 1, max: 100000000, step: 1 } }}
        value={text}
        disabled={disabled}
        error={!valid}
        helperText={valid ? undefined : 'Enter a whole number from 1 to 100,000,000'}
        onChange={(e) => setText(e.target.value)}
        onBlur={() => void commit()}
        onKeyDown={(e) => {
          if (e.key === 'Enter') void commit();
        }}
        fullWidth
      />
      <Typography variant="caption" sx={{ color: 'text.secondary' }}>
        Range: 1 to 100,000,000 shoes. More shoes provide more accurate results but take longer to run.
      </Typography>
    </Stack>
  );
}
