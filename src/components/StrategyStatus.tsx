import { Alert, Box, Card, CardContent, Chip, Typography } from '@mui/material';
import { useEffect, useState } from 'react';
import { api } from '@/api';
import type { BlackjackRules } from '@/types';

interface StrategyStatusProps {
  rules: BlackjackRules;
}

interface StrategyState {
  loaded: boolean;
  name: string;
  rulesSummary: string;
  error: string | null;
}

export function StrategyStatus({ rules }: StrategyStatusProps) {
  const [strategyInfo, setStrategyInfo] = useState<StrategyState | null>(null);

  useEffect(() => {
    let live = true;
    api.strategyInfo(rules).then(
      (info) => {
        if (live) setStrategyInfo({ loaded: true, name: info.name, rulesSummary: info.summary, error: null });
      },
      (err: unknown) => {
        if (live) {
          setStrategyInfo({
            loaded: false,
            name: '',
            rulesSummary: '',
            error: err instanceof Error ? err.message : 'Unknown error',
          });
        }
      },
    );
    return () => {
      live = false;
    };
  }, [rules]);

  return (
    <Card variant="outlined">
      <CardContent>
        <Box sx={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', mb: 2 }}>
          <Typography variant="subtitle1" sx={{ fontWeight: 600 }}>
            Active Strategy
          </Typography>
          {strategyInfo && (
            <Chip size="small" color={strategyInfo.loaded ? 'success' : 'error'} label={strategyInfo.loaded ? 'Loaded' : 'Error'} />
          )}
        </Box>

        {strategyInfo?.loaded && (
          <Box>
            <Box sx={{ p: 1.5, borderRadius: 1, bgcolor: 'grey.100', mb: 1 }}>
              <Typography variant="body2" sx={{ fontWeight: 600, mb: 0.5 }}>
                {strategyInfo.name}
              </Typography>
              <Typography variant="caption" sx={{ color: 'text.secondary' }}>
                {`Rules: ${strategyInfo.rulesSummary}`}
              </Typography>
            </Box>
            <Typography variant="caption" sx={{ color: 'text.secondary' }}>
              Strategy automatically updates when rule configuration changes
            </Typography>
          </Box>
        )}

        {strategyInfo?.error && (
          <Alert severity="error" sx={{ mt: 2 }}>
            {strategyInfo.error}
          </Alert>
        )}
      </CardContent>
    </Card>
  );
}
