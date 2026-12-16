import { describe, expect, it } from 'vitest';
import { appTheme } from '@/theme';

describe('appTheme', () => {
  it('uses the system font stack', () => {
    expect(appTheme.typography.fontFamily).toBe(
      'system-ui, -apple-system, "Segoe UI", Roboto, "Helvetica Neue", Arial, sans-serif',
    );
  });
});
