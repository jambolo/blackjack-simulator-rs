import { createRoot } from 'react-dom/client';
import { CssBaseline, ThemeProvider } from '@mui/material';
import { ErrorBoundary } from 'react-error-boundary';

import { ErrorFallback } from './ErrorFallback';
import { Root } from './Root';
import { appTheme } from './theme';

import './main.css';
import './index.css';

createRoot(document.getElementById('root')!).render(
  <ThemeProvider theme={appTheme}>
    <CssBaseline />
    <ErrorBoundary FallbackComponent={ErrorFallback}>
      <Root />
    </ErrorBoundary>
  </ThemeProvider>,
);
