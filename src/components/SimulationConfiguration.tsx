import { Stack, Typography } from '@mui/material';
import { api } from '@/api';
import type { SimulationConfig } from '@/types';
import { CountField } from './CountField';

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
  return (
    <Stack spacing={1.5}>
      <CountField
        id="shoe-count"
        label="Number of Shoes to Simulate"
        value={simulationConfig.shoeCount}
        max={100000000}
        clamp={api.clampShoeCount}
        onCommit={(shoeCount) => onSimulationConfigChange({ ...simulationConfig, shoeCount })}
        disabled={disabled}
      />
      <Typography variant="caption" sx={{ color: 'text.secondary' }}>
        Range: 1 to 100,000,000 shoes. More shoes provide more accurate results but take longer to run.
      </Typography>
    </Stack>
  );
}
