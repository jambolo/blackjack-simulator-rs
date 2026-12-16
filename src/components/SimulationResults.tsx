import { Box, Button, Card, CardContent, Paper, Tab, Tabs, Typography } from '@mui/material';
import { api } from '@/api';
import type { SimulationStats, BlackjackRules, SimulationConfig, TrueCountChart } from '@/types';
import { lazy, ReactNode, Suspense, useState } from 'react';
import { TrendUp, TrendDown, Trophy, Download } from '@phosphor-icons/react';

const TrueCountWinRates = lazy(() => import('@/components/TrueCountWinRates').then((m) => ({ default: m.TrueCountWinRates })));

function TabPanel({ value, index, children }: { value: number; index: number; children: ReactNode }) {
  if (value !== index) return null;
  return <Box sx={{ pt: 3 }}>{children}</Box>;
}

function StatPanel({ title, value, isPositive }: { title: string; value: string; isPositive?: boolean }) {
  return (
    <Paper variant="outlined" sx={{ p: 2 }}>
      <Box sx={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
        <Box>
          <Typography variant="body2" sx={{ color: 'text.secondary' }}>
            {title}
          </Typography>
          <Typography
            variant="h5"
            sx={{ fontWeight: 700, color: isPositive === undefined ? 'text.primary' : isPositive ? 'success.main' : 'error.main' }}
          >
            {value}
          </Typography>
        </Box>
        {isPositive === undefined ? null : isPositive ? (
          <TrendUp size={28} color="#2e7d32" />
        ) : (
          <TrendDown size={28} color="#d32f2f" />
        )}
      </Box>
    </Paper>
  );
}

function MetricCard({ label, value, percent, color }: { label: string; value: string; percent: string; color: string }) {
  return (
    <Paper variant="outlined" sx={{ p: 2, textAlign: 'center', borderColor: color }}>
      <Typography variant="h5" sx={{ color, fontWeight: 700 }}>
        {value}
      </Typography>
      <Typography variant="body2" sx={{ color }}>
        {label}
      </Typography>
      <Typography variant="caption" sx={{ color }}>
        {percent}
      </Typography>
    </Paper>
  );
}

interface SimulationResultsProps {
  stats: SimulationStats;
  strategyName?: string;
  trueCountChart: TrueCountChart;
  rules?: BlackjackRules;
  simulationConfig?: SimulationConfig;
  onNotify?: (message: string, severity: 'success' | 'info' | 'error') => void;
}

export function SimulationResults({
  stats,
  strategyName = 'Unknown Strategy',
  trueCountChart,
  rules,
  simulationConfig,
  onNotify,
}: SimulationResultsProps) {
  const [tab, setTab] = useState(0);

  const formatNumber = (num: number) => {
    return new Intl.NumberFormat().format(num);
  };

  const formatPercent = (num: number, decimals = 2) => {
    return `${num.toFixed(decimals)}%`;
  };

  const formatCurrency = (num: number, decimals = 2) => {
    const sign = num >= 0 ? '+' : '';
    return `${sign}${num.toFixed(decimals)}`;
  };

  const formatNetWinnings = (num: number) => {
    const sign = num >= 0 ? '+' : '-';
    const abs = Math.abs(num);
    if (abs > 100000) {
      return `${sign}${Math.round(abs / 1000).toLocaleString()}k units`;
    }
    return `${sign}${abs.toLocaleString(undefined, { minimumFractionDigits: 2, maximumFractionDigits: 2 })} units`;
  };

  const handleExportJSON = async () => {
    try {
      const saved = await api.exportResults(rules ?? null, simulationConfig ?? null, stats);
      if (saved && onNotify) {
        onNotify('Results exported successfully', 'success');
      }
    } catch (error) {
      if (onNotify) {
        onNotify(`Export failed: ${error instanceof Error ? error.message : String(error)}`, 'error');
      }
    }
  };

  const resolvedHands = stats.wins + stats.losses + stats.pushes;
  const handPercent = (count: number) => (resolvedHands > 0 ? (count / resolvedHands) * 100 : 0);
  const roundPercent = (count: number) => (stats.totalHands > 0 ? (count / stats.totalHands) * 100 : 0);

  const avgHandsPerShoe = stats.totalShoes > 0 ? stats.totalHands / stats.totalShoes : 0;
  const avgWinPerHand = stats.totalHands > 0 ? stats.netWinnings / stats.totalHands : 0;

  return (
    <Card variant="outlined">
      <CardContent>
        <Box sx={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', mb: 2 }}>
          <Typography variant="h6" sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
            <Trophy size={24} />
            Simulation Results (flat 1-unit bet)
          </Typography>
          <Button onClick={() => void handleExportJSON()} variant="outlined" size="small" startIcon={<Download size={16} />}>
            Export JSON
          </Button>
        </Box>

        <Box sx={{ mb: 2, p: 1.5, borderRadius: 1, bgcolor: 'grey.100' }}>
          <Typography variant="body2" sx={{ color: 'text.secondary' }}>
            <Box component="span" sx={{ fontWeight: 700, color: 'text.primary' }}>
              Strategy Used:
            </Box>{' '}
            {strategyName}
          </Typography>
        </Box>

        <Tabs value={tab} onChange={(_, value) => setTab(value)} variant="fullWidth">
          <Tab label="Overview" />
          <Tab label="Hand Outcomes" />
          <Tab label="Player Actions" />
          <Tab label="Card Counting" />
        </Tabs>

        <TabPanel value={tab} index={0}>
          <Box
            sx={{
              display: 'grid',
              gap: 2,
              gridTemplateColumns: { xs: '1fr', md: '1fr 1fr', lg: 'repeat(4, 1fr)' },
              mb: 3,
            }}
          >
            <StatPanel title="House Edge" value={formatPercent(stats.houseEdge)} isPositive={stats.houseEdge <= 0} />
            <StatPanel title="Net Winnings" value={formatNetWinnings(stats.netWinnings)} isPositive={stats.netWinnings >= 0} />
            <StatPanel title="Win Rate (excl. pushes)" value={formatPercent(stats.winRate)} />
            <StatPanel
              title="Avg Win per Round"
              value={`${formatCurrency(avgWinPerHand, 4)} units`}
              isPositive={avgWinPerHand >= 0}
            />
          </Box>

          <Typography variant="subtitle1" sx={{ mb: 1 }}>
            Game Statistics
          </Typography>
          <Box sx={{ display: 'grid', gap: 1 }}>
            <Box sx={{ display: 'flex', justifyContent: 'space-between' }}>
              <Typography variant="body2" sx={{ color: 'text.secondary' }}>
                Total Hands Played:
              </Typography>
              <Typography variant="body2" sx={{ fontWeight: 600 }}>
                {formatNumber(stats.totalHands)}
              </Typography>
            </Box>
            <Box sx={{ display: 'flex', justifyContent: 'space-between' }}>
              <Typography variant="body2" sx={{ color: 'text.secondary' }}>
                Shoes Completed:
              </Typography>
              <Typography variant="body2" sx={{ fontWeight: 600 }}>
                {formatNumber(stats.totalShoes)}
              </Typography>
            </Box>
            <Box sx={{ display: 'flex', justifyContent: 'space-between' }}>
              <Typography variant="body2" sx={{ color: 'text.secondary' }}>
                Avg Hands per Shoe:
              </Typography>
              <Typography variant="body2" sx={{ fontWeight: 600 }}>
                {avgHandsPerShoe.toFixed(1)}
              </Typography>
            </Box>
            <Box sx={{ display: 'flex', justifyContent: 'space-between' }}>
              <Typography variant="body2" sx={{ color: 'text.secondary' }}>
                Standard Deviation per Round:
              </Typography>
              <Typography variant="body2" sx={{ fontWeight: 600 }}>{`${stats.standardDeviation.toFixed(3)} units`}</Typography>
            </Box>
            <Box sx={{ display: 'flex', justifyContent: 'space-between' }}>
              <Typography variant="body2" sx={{ color: 'text.secondary' }}>
                House Edge Standard Error:
              </Typography>
              <Typography variant="body2" sx={{ fontWeight: 600 }}>{`±${stats.houseEdgeStandardError.toFixed(3)}%`}</Typography>
            </Box>
          </Box>
        </TabPanel>

        <TabPanel value={tab} index={1}>
          <Box
            sx={{
              display: 'grid',
              gap: 2,
              gridTemplateColumns: { xs: '1fr 1fr', md: 'repeat(4, 1fr)' },
            }}
          >
            <MetricCard
              label="Wins"
              value={formatNumber(stats.wins)}
              percent={formatPercent(handPercent(stats.wins))}
              color="#2e7d32"
            />
            <MetricCard
              label="Losses"
              value={formatNumber(stats.losses)}
              percent={formatPercent(handPercent(stats.losses))}
              color="#d32f2f"
            />
            <MetricCard
              label="Pushes"
              value={formatNumber(stats.pushes)}
              percent={formatPercent(handPercent(stats.pushes))}
              color="#546e7a"
            />
            <MetricCard
              label="Blackjacks"
              value={formatNumber(stats.blackjacks)}
              percent={formatPercent(handPercent(stats.blackjacks))}
              color="#b88a2a"
            />
          </Box>
          <Typography variant="caption" sx={{ color: 'text.secondary', display: 'block', mt: 1 }}>
            {`Percentages are of ${formatNumber(resolvedHands)} resolved hands (split hands counted separately; blackjacks are included in wins).`}
          </Typography>
        </TabPanel>

        <TabPanel value={tab} index={2}>
          <Box
            sx={{
              display: 'grid',
              gap: 2,
              gridTemplateColumns: { xs: '1fr 1fr', md: 'repeat(3, 1fr)' },
            }}
          >
            <MetricCard
              label="Doubles"
              value={formatNumber(stats.doubles)}
              percent={formatPercent(roundPercent(stats.doubles))}
              color="#1565c0"
            />
            <MetricCard
              label="Splits"
              value={formatNumber(stats.splits)}
              percent={formatPercent(roundPercent(stats.splits))}
              color="#6a1b9a"
            />
            <MetricCard
              label="Surrenders"
              value={formatNumber(stats.surrenders)}
              percent={formatPercent(roundPercent(stats.surrenders))}
              color="#ef6c00"
            />
          </Box>
          <Typography variant="caption" sx={{ color: 'text.secondary', display: 'block', mt: 1 }}>
            {`Percentages are per round (${formatNumber(stats.totalHands)} rounds).`}
          </Typography>
        </TabPanel>

        <TabPanel value={tab} index={3}>
          <Suspense
            fallback={
              <Box sx={{ height: 256, display: 'flex', alignItems: 'center', justifyContent: 'center' }}>
                <Typography>Loading chart...</Typography>
              </Box>
            }
          >
            <TrueCountWinRates chart={trueCountChart} />
          </Suspense>
        </TabPanel>
      </CardContent>
    </Card>
  );
}
