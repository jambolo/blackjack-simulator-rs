import { useEffect, useState } from 'react';
import { Stack, Typography } from '@mui/material';
import { api } from '@/api';
import { CountField } from './CountField';

interface BatchConfigurationProps {
  batchCount: number;
  shoesPerBatch: number;
  maxBatchCount: number;
  onBatchCountChange: (batchCount: number) => void;
  disabled?: boolean;
}

// The run size in batches of shoes, for runs on the GPU.
export function BatchConfiguration({
  batchCount,
  shoesPerBatch,
  maxBatchCount,
  onBatchCountChange,
  disabled = false,
}: BatchConfigurationProps) {
  const [typedCount, setTypedCount] = useState<number | null>(batchCount);

  useEffect(() => setTypedCount(batchCount), [batchCount]);

  return (
    <Stack spacing={1.5}>
      <CountField
        id="batch-count"
        label="Number of Batches to Simulate"
        value={batchCount}
        max={maxBatchCount}
        clamp={api.clampBatchCount}
        onCommit={onBatchCountChange}
        onEdit={setTypedCount}
        disabled={disabled}
      />
      <Typography variant="body1" sx={{ fontWeight: 600 }}>
        Total: {typedCount === null ? '–' : (typedCount * shoesPerBatch).toLocaleString()} shoes
      </Typography>
      <Typography variant="caption" sx={{ color: 'text.secondary' }}>
        Range: 1 to {maxBatchCount.toLocaleString()} batches of {shoesPerBatch.toLocaleString()} shoes. More shoes provide more
        accurate results but take longer to run.
      </Typography>
    </Stack>
  );
}
