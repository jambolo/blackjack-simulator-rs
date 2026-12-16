import WarningAmberIcon from '@mui/icons-material/WarningAmber';
import RefreshIcon from '@mui/icons-material/Refresh';
import type { FallbackProps } from 'react-error-boundary';
import { Alert, AlertTitle, Box, Button, Paper, Typography } from '@mui/material';
import { BATCH_COUNT_STORAGE_KEY, RULES_STORAGE_KEY, SIMULATION_CONFIG_STORAGE_KEY } from '@/storage';

export const ErrorFallback = ({ error, resetErrorBoundary }: FallbackProps) => {
  const handleTryAgain = () => {
    try {
      localStorage.removeItem(RULES_STORAGE_KEY);
      localStorage.removeItem(SIMULATION_CONFIG_STORAGE_KEY);
      localStorage.removeItem(BATCH_COUNT_STORAGE_KEY);
    } catch {
      // Ignore storage failures.
    }
    resetErrorBoundary();
  };

  return (
    <Box sx={{ minHeight: '100vh', display: 'flex', alignItems: 'center', justifyContent: 'center', p: 2 }}>
      <Box sx={{ width: '100%', maxWidth: 520 }}>
        <Alert severity="error" icon={<WarningAmberIcon />} sx={{ mb: 3 }}>
          <AlertTitle>Runtime Error</AlertTitle>
          Something unexpected happened while running the application.
        </Alert>

        <Paper variant="outlined" sx={{ p: 2, mb: 3 }}>
          <Typography variant="subtitle2" sx={{ color: 'text.secondary', mb: 1 }}>
            Error Details
          </Typography>
          <Box
            component="pre"
            sx={{
              m: 0,
              p: 1.5,
              borderRadius: 1,
              overflow: 'auto',
              maxHeight: 160,
              bgcolor: 'grey.100',
              color: 'error.main',
              fontSize: 12,
            }}
          >
            {error instanceof Error ? error.message : String(error)}
          </Box>
        </Paper>

        <Button onClick={handleTryAgain} fullWidth variant="outlined" startIcon={<RefreshIcon />}>
          Try Again
        </Button>
      </Box>
    </Box>
  );
};
