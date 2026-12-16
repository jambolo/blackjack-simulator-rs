import SettingsIcon from '@mui/icons-material/Settings';
import {
  Box,
  Button,
  Card,
  CardContent,
  FormControl,
  FormControlLabel,
  InputLabel,
  MenuItem,
  Select,
  Stack,
  Switch,
  Typography,
} from '@mui/material';
import type { BlackjackRules } from '@/types';

interface RuleConfigurationProps {
  rules: BlackjackRules;
  onRulesChange: (rules: BlackjackRules) => void;
  defaultRules: BlackjackRules;
  validPenetrations: Record<number, number[]>;
  disabled?: boolean;
}

export function RuleConfiguration({
  rules,
  onRulesChange,
  defaultRules,
  validPenetrations: penetrationsByDeckCount,
  disabled = false,
}: RuleConfigurationProps) {
  const updateRule = <K extends keyof BlackjackRules>(key: K, value: BlackjackRules[K]) => {
    const newRules = { ...rules, [key]: value };

    // Auto-adjust penetration if deck count changes
    if (key === 'deckCount') {
      const validPenetrations = penetrationsByDeckCount[value as BlackjackRules['deckCount']] ?? [];
      if (validPenetrations.length > 0 && !validPenetrations.includes(rules.penetration)) {
        newRules.penetration = validPenetrations[validPenetrations.length - 1] as 0.5 | 1 | 1.5 | 2;
      }
    }

    onRulesChange(newRules);
  };

  const resetToDefaults = () => {
    onRulesChange(defaultRules);
  };

  const validPenetrations = penetrationsByDeckCount[rules.deckCount] ?? [];

  return (
    <Card variant="outlined">
      <CardContent>
        <Stack direction="row" sx={{ alignItems: 'center', justifyContent: 'space-between', mb: 3 }}>
          <Stack direction="row" spacing={1.5} sx={{ alignItems: 'center' }}>
            <SettingsIcon color="primary" />
            <Typography variant="h6">Game Rules Configuration</Typography>
          </Stack>
          <Button variant="text" onClick={resetToDefaults} disabled={disabled}>
            Reset to Defaults
          </Button>
        </Stack>

        <Box
          sx={{
            display: 'grid',
            gap: 3,
            gridTemplateColumns: { xs: '1fr', md: '1fr 1fr' },
          }}
        >
          <Stack spacing={2}>
            <Typography variant="subtitle1" color="primary">
              Deck Configuration
            </Typography>

            <FormControl fullWidth>
              <InputLabel id="deck-count-label">Number of Decks</InputLabel>
              <Select
                labelId="deck-count-label"
                id="deck-count"
                disabled={disabled}
                value={rules.deckCount}
                label="Number of Decks"
                onChange={(event) => updateRule('deckCount', Number(event.target.value) as 1 | 2 | 6)}
              >
                <MenuItem value={1}>Single Deck</MenuItem>
                <MenuItem value={2}>Double Deck</MenuItem>
                <MenuItem value={6}>6-Deck Shoe</MenuItem>
              </Select>
            </FormControl>

            <FormControl fullWidth>
              <InputLabel id="penetration-label">Decks Left at Reshuffle</InputLabel>
              <Select
                labelId="penetration-label"
                id="penetration"
                disabled={disabled}
                value={rules.penetration}
                label="Decks Left at Reshuffle"
                onChange={(event) => updateRule('penetration', Number(event.target.value) as 0.5 | 1 | 1.5 | 2)}
              >
                {validPenetrations.map((penetration) => (
                  <MenuItem key={penetration} value={penetration}>
                    {penetration === 0.5 ? '1/2 Deck' : `${penetration} Deck${penetration > 1 ? 's' : ''}`}
                  </MenuItem>
                ))}
              </Select>
            </FormControl>
          </Stack>

          <Stack spacing={1}>
            <Typography variant="subtitle1" color="primary">
              Player and Dealer Rules
            </Typography>
            <FormControlLabel
              control={
                <Switch
                  id="dealer-soft-17"
                  disabled={disabled}
                  checked={rules.dealerHitsSoft17}
                  onChange={(_, checked) => updateRule('dealerHitsSoft17', checked)}
                />
              }
              label="Dealer Hits Soft 17"
            />
            <FormControlLabel
              control={
                <Switch
                  id="double-after-split"
                  disabled={disabled}
                  checked={rules.doubleAfterSplit}
                  onChange={(_, checked) => updateRule('doubleAfterSplit', checked)}
                />
              }
              label="Double After Split (DAS)"
            />
            <FormControlLabel
              control={
                <Switch
                  id="resplit-aces"
                  disabled={disabled}
                  checked={rules.resplitAces}
                  onChange={(_, checked) => updateRule('resplitAces', checked)}
                />
              }
              label="Resplit Aces (RSA)"
            />
            <FormControlLabel
              control={
                <Switch
                  id="hit-split-aces"
                  disabled={disabled}
                  checked={rules.hitAfterSplitAces}
                  onChange={(_, checked) => updateRule('hitAfterSplitAces', checked)}
                />
              }
              label="Hit After Split Aces (HSA)"
            />
            <FormControlLabel
              control={
                <Switch
                  id="late-surrender"
                  disabled={disabled}
                  checked={rules.lateSurrender}
                  onChange={(_, checked) => updateRule('lateSurrender', checked)}
                />
              }
              label="Late Surrender (LS)"
            />
            <FormControlLabel
              control={
                <Switch
                  id="enhc"
                  disabled={disabled}
                  checked={rules.peekStyle === 'european'}
                  onChange={(_, checked) => updateRule('peekStyle', checked ? 'european' : 'american')}
                />
              }
              label="European No Hole Card (ENHC)"
            />
          </Stack>
        </Box>

        <Box sx={{ mt: 3 }}>
          <Typography variant="subtitle1" color="primary" sx={{ mb: 1 }}>
            Fixed Rules Summary
          </Typography>
          <Typography variant="body2" sx={{ color: 'text.secondary' }}>
            Split up to 4 hands <em>(alternatives: 2 or 3 hands)</em>
          </Typography>
          <Typography variant="body2" sx={{ color: 'text.secondary' }}>
            Double on any first two cards <em>(alternatives: 9–11 or 10–11 only)</em>
          </Typography>
          <Typography variant="body2" sx={{ color: 'text.secondary' }}>
            Blackjack pays 3:2 <em>(alternative: 6:5)</em>
          </Typography>
        </Box>
      </CardContent>
    </Card>
  );
}
