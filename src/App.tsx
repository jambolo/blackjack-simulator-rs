import { useEffect, useRef, useState } from 'react';
import { Alert, Box, Button, Card, CardContent, Container, Divider, Snackbar, Stack, Typography } from '@mui/material';
import { RuleConfiguration } from '@/components/RuleConfiguration';
import { SimulationConfiguration } from '@/components/SimulationConfiguration';
import { SimulationProgress } from '@/components/SimulationProgress';
import { SimulationResults } from '@/components/SimulationResults';
import { StrategyStatus } from '@/components/StrategyStatus';
import { PerformanceStats } from '@/components/PerformanceStats';
import { BettingReturns } from '@/components/BettingReturns';
import { api } from '@/api';
import type { BlackjackRules, Bootstrap, RunSettings, SimulationConfig, SimulationReport, SimulationStats } from '@/types';
import { Play, Square } from '@phosphor-icons/react';
import { useLocalStorage } from '@/hooks/use-local-storage';
import { RULES_STORAGE_KEY, SIMULATION_CONFIG_STORAGE_KEY } from '@/storage';

type NoticeSeverity = 'success' | 'info' | 'error';

interface NoticeState {
  open: boolean;
  message: string;
  severity: NoticeSeverity;
}

interface AppProps {
  bootstrap: Bootstrap;
}

function App({ bootstrap }: AppProps) {
  const [rules, setRules] = useLocalStorage<BlackjackRules>(RULES_STORAGE_KEY, bootstrap.rules);
  const [simulationConfig, setSimulationConfig] = useLocalStorage<SimulationConfig>(
    SIMULATION_CONFIG_STORAGE_KEY,
    bootstrap.simulationConfig,
  );
  const [effectiveWorkers, setEffectiveWorkers] = useState(bootstrap.workerCount);
  const [isSimulating, setIsSimulating] = useState(false);
  const [progress, setProgress] = useState(0);
  const [currentStats, setCurrentStats] = useState<SimulationStats | null>(null);
  const [finalResult, setFinalResult] = useState<{ report: SimulationReport; settings: RunSettings } | null>(null);
  const [abortController, setAbortController] = useState<AbortController | null>(null);
  const abortControllerRef = useRef<AbortController | null>(null);
  const [runWorkerCount, setRunWorkerCount] = useState(1);
  const [runIsMultiThreaded, setRunIsMultiThreaded] = useState(false);
  const [simulationStartTime, setSimulationStartTime] = useState<number | null>(null);
  const [simulationEndTime, setSimulationEndTime] = useState<number | null>(null);
  const [notice, setNotice] = useState<NoticeState>({
    open: false,
    message: '',
    severity: 'info',
  });

  // The worker count depends on the shoe count; the backend owns the rule.
  useEffect(() => {
    let live = true;
    api.effectiveWorkerCount(simulationConfig.shoeCount).then(
      (count) => {
        if (live) setEffectiveWorkers(count);
      },
      () => {},
    );
    return () => {
      live = false;
    };
  }, [simulationConfig.shoeCount]);

  const showNotice = (message: string, severity: NoticeSeverity) => {
    setNotice({ open: true, message, severity });
  };

  const handleStartSimulation = async () => {
    if (isSimulating) {
      // Stop simulation
      if (abortController) {
        abortController.abort();
      }
      setIsSimulating(false);
      setAbortController(null);
      abortControllerRef.current = null;
      showNotice('Simulation stopped', 'info');
      return;
    }

    // Start simulation
    setIsSimulating(true);
    setProgress(0);
    setCurrentStats(null);
    setFinalResult(null);
    const settings: RunSettings = { rules: { ...rules }, simulationConfig: { ...simulationConfig } };
    setSimulationStartTime(Date.now());
    setSimulationEndTime(null);

    const controller = new AbortController();
    abortControllerRef.current = controller;
    setAbortController(controller);
    setRunWorkerCount(effectiveWorkers);
    setRunIsMultiThreaded(bootstrap.multiThreaded);

    try {
      showNotice('Starting blackjack simulation...', 'info');

      const report = await api.runSimulation(
        settings.rules,
        settings.simulationConfig.shoeCount,
        (progressPercent, stats) => {
          if (controller.signal.aborted) return;
          setProgress(progressPercent);
          // Only update stats if they contain actual data (totalHands > 0)
          // This prevents displaying accumulated stats during progress updates
          if (stats.totalHands > 0) {
            setCurrentStats(stats);
          }
        },
        controller.signal,
      );

      if (!controller.signal.aborted) {
        const stats = report.stats;
        setFinalResult({ report, settings });
        setProgress(100);
        setSimulationEndTime(Date.now());
        const shoeCount = settings.simulationConfig.shoeCount;
        showNotice(
          `Simulation complete. Played ${stats.totalHands.toLocaleString()} hands across ${stats.totalShoes.toLocaleString()} shoes (${shoeCount.toLocaleString()} requested).`,
          'success',
        );
      }
    } catch (error) {
      const isAbort = typeof error === 'object' && error !== null && (error as { name?: unknown }).name === 'AbortError';
      if (!isAbort) {
        showNotice(`Simulation failed: ${error instanceof Error ? error.message : String(error)}`, 'error');
      }
    } finally {
      if (abortControllerRef.current === controller) {
        abortControllerRef.current = null;
        setIsSimulating(false);
        setAbortController(null);
      }
    }
  };

  const simulationComplete = finalResult && !isSimulating;

  return (
    <Box sx={{ minHeight: '100vh', py: 6 }}>
      <Container maxWidth="xl">
        <Stack spacing={4}>
          <Box sx={{ textAlign: 'center' }}>
            <Typography variant="h4" gutterBottom>
              Blackjack Simulation Tool
            </Typography>
            <Typography variant="body1" sx={{ color: 'text.secondary', maxWidth: 720, mx: 'auto' }}>
              Analyze different blackjack rule variations using basic strategy.
            </Typography>
          </Box>

          <Box
            sx={{
              display: 'grid',
              gap: 3,
              gridTemplateColumns: { xs: '1fr', lg: '2fr 1fr' },
            }}
          >
            <RuleConfiguration
              rules={rules}
              onRulesChange={setRules}
              defaultRules={bootstrap.defaultRules}
              validPenetrations={bootstrap.validPenetrations}
              disabled={isSimulating}
            />
            <StrategyStatus rules={rules} />
          </Box>

          <Card variant="outlined">
            <CardContent>
              <Stack direction={{ xs: 'column', md: 'row' }} spacing={2} sx={{ justifyContent: 'space-between', mb: 2 }}>
                <Box>
                  <Typography variant="h6">Simulation Control</Typography>
                  <Typography variant="body2" sx={{ color: 'text.secondary' }}>
                    Run {simulationConfig.shoeCount.toLocaleString()} complete shoes using basic strategy
                  </Typography>
                  <Typography variant="caption" sx={{ color: 'text.secondary' }}>
                    {bootstrap.multiThreaded
                      ? `Multi-threaded simulation using ${effectiveWorkers} ${effectiveWorkers === 1 ? 'worker' : 'workers'}`
                      : 'Single-threaded simulation (Web Workers unavailable)'}
                  </Typography>
                </Box>
                <Button
                  onClick={handleStartSimulation}
                  size="large"
                  color={isSimulating ? 'error' : 'primary'}
                  variant="contained"
                  startIcon={isSimulating ? <Square size={18} /> : <Play size={18} />}
                  sx={{ minWidth: 180, alignSelf: { xs: 'stretch', md: 'center' } }}
                >
                  {isSimulating ? 'Stop' : 'Start Simulation'}
                </Button>
              </Stack>

              <Divider sx={{ my: 2 }} />
              <Typography variant="subtitle1" sx={{ mb: 2 }}>
                Simulation Configuration
              </Typography>
              <SimulationConfiguration
                simulationConfig={simulationConfig}
                onSimulationConfigChange={setSimulationConfig}
                disabled={isSimulating}
              />
            </CardContent>
          </Card>

          {(isSimulating || currentStats) && (
            <SimulationProgress
              progress={progress}
              isRunning={isSimulating}
              currentStats={currentStats || undefined}
              workerCount={runWorkerCount}
              isMultiThreaded={runIsMultiThreaded}
            />
          )}

          {simulationComplete && (
            <Stack spacing={3}>
              <PerformanceStats
                startTime={simulationStartTime || undefined}
                endTime={simulationEndTime || undefined}
                totalHands={finalResult.report.stats.totalHands}
                isMultiThreaded={runIsMultiThreaded}
                workerCount={runWorkerCount}
              />
              <SimulationResults
                stats={finalResult.report.stats}
                strategyName={finalResult.report.strategyName}
                trueCountChart={finalResult.report.trueCountChart}
                rules={finalResult.settings.rules}
                simulationConfig={finalResult.settings.simulationConfig}
                onNotify={(message, severity) => showNotice(message, severity)}
              />
              <BettingReturns summary={finalResult.report.bettingSummary} />
            </Stack>
          )}
        </Stack>
      </Container>
      <Snackbar
        open={notice.open}
        autoHideDuration={3500}
        onClose={() => setNotice((prev) => ({ ...prev, open: false }))}
        anchorOrigin={{ vertical: 'bottom', horizontal: 'center' }}
      >
        <Alert
          onClose={() => setNotice((prev) => ({ ...prev, open: false }))}
          severity={notice.severity}
          variant="filled"
          sx={{ width: '100%' }}
        >
          {notice.message}
        </Alert>
      </Snackbar>
    </Box>
  );
}

export default App;
