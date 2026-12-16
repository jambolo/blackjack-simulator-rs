import {
  Box,
  Card,
  CardContent,
  Paper,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  Typography,
} from '@mui/material';
import type { BettingSummary } from '@/types';

interface BettingReturnsProps {
  summary: BettingSummary;
}

export function BettingReturns({ summary }: BettingReturnsProps) {
  const { totalReturns, avgReturnPerRound } = summary;

  return (
    <Card variant="outlined">
      <CardContent>
        <Typography variant="h6" sx={{ mb: 1 }}>
          Betting Returns by True Count
        </Typography>
        <Typography variant="body2" sx={{ color: 'text.secondary', mb: 1 }}>
          Simulated betting returns using card counting strategy.
        </Typography>
        <Box sx={{ mt: 1, p: 1.5, borderRadius: 1, bgcolor: 'grey.100' }}>
          <Typography variant="subtitle2">Betting Strategy</Typography>
          <Typography variant="caption" sx={{ display: 'block' }}>
            True Count ≤ -3: Bet = 0 (no play)
          </Typography>
          <Typography variant="caption" sx={{ display: 'block' }}>
            True Count -2, -1, 0: Bet = 0.5 units
          </Typography>
          <Typography variant="caption" sx={{ display: 'block' }}>
            True Count 1 to 4: Bet = True Count units
          </Typography>
          <Typography variant="caption" sx={{ display: 'block' }}>
            True Count ≥ 5: Bet = 8 units
          </Typography>
        </Box>

        {summary.columns.length > 0 && (
          <>
            <Box
              sx={{
                mt: 2,
                mb: 3,
                p: 2,
                borderRadius: 1,
                bgcolor: 'rgba(31,122,77,0.08)',
                display: 'grid',
                gap: 2,
                gridTemplateColumns: { xs: '1fr', sm: '1fr 1fr' },
              }}
            >
              <Box>
                <Typography variant="body2" sx={{ color: 'text.secondary' }}>
                  Total Returns
                </Typography>
                <Typography variant="h5" sx={{ fontWeight: 700, color: totalReturns >= 0 ? 'success.main' : 'error.main' }}>
                  {totalReturns >= 0 ? '+' : ''}
                  {totalReturns.toFixed(2)} units
                </Typography>
              </Box>
              <Box>
                <Typography variant="body2" sx={{ color: 'text.secondary' }}>
                  Avg Return per Round (all rounds)
                </Typography>
                <Typography variant="h5" sx={{ fontWeight: 700, color: avgReturnPerRound >= 0 ? 'success.main' : 'error.main' }}>
                  {avgReturnPerRound >= 0 ? '+' : ''}
                  {avgReturnPerRound.toFixed(3)} units
                </Typography>
              </Box>
            </Box>

            <TableContainer component={Paper} variant="outlined">
              <Table size="small">
                <TableHead>
                  <TableRow>
                    <TableCell></TableCell>
                    {summary.columns.map((item) => (
                      <TableCell key={item.label} align="right" sx={{ fontWeight: 600 }}>
                        {item.label}
                      </TableCell>
                    ))}
                  </TableRow>
                </TableHead>
                <TableBody>
                  <TableRow>
                    <TableCell sx={{ fontWeight: 600 }}>Bet Size</TableCell>
                    {summary.columns.map((item) => (
                      <TableCell key={item.label} align="right">
                        {item.betAmount.toFixed(1)}
                      </TableCell>
                    ))}
                  </TableRow>
                  <TableRow>
                    <TableCell sx={{ fontWeight: 600 }}>Total Returns</TableCell>
                    {summary.columns.map((item) => (
                      <TableCell
                        key={item.label}
                        align="right"
                        sx={{ color: item.totalReturns >= 0 ? 'success.main' : 'error.main', fontWeight: 600 }}
                      >
                        {item.totalReturns >= 0 ? '+' : ''}
                        {item.totalReturns.toFixed(2)}
                      </TableCell>
                    ))}
                  </TableRow>
                </TableBody>
              </Table>
            </TableContainer>
          </>
        )}

        {summary.columns.length === 0 && (
          <Box sx={{ py: 6, textAlign: 'center', color: 'text.secondary' }}>
            <Typography variant="h6" sx={{ mb: 0.5 }}>
              No Data Available
            </Typography>
            <Typography variant="body2">Run a simulation to see betting returns by true count.</Typography>
          </Box>
        )}
      </CardContent>
    </Card>
  );
}
