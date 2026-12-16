import { useEffect, useState } from 'react';
import { TextField } from '@mui/material';

interface CountFieldProps {
  id: string;
  label: string;
  value: number;
  max: number;
  /** Backend rule that turns any number into an allowed count. */
  clamp: (value: number) => Promise<number>;
  onCommit: (value: number) => void;
  /** Called with the typed count on every edit, or null while it is invalid. */
  onEdit?: (value: number | null) => void;
  disabled?: boolean;
}

// A whole number from 1 to max as free text, committed on blur or Enter.
export function CountField({ id, label, value, max, clamp, onCommit, onEdit, disabled = false }: CountFieldProps) {
  const [text, setText] = useState(String(value));

  const parse = (input: string) => {
    const t = input.trim();
    const n = Number(t);
    return /^\d+$/.test(t) && n >= 1 && n <= max ? n : null;
  };

  const show = (input: string) => {
    setText(input);
    onEdit?.(parse(input));
  };

  useEffect(() => setText(String(value)), [value]);

  const commit = async () => {
    const t = text.trim();
    const n = Number(t);
    if (t === '' || !Number.isFinite(n)) {
      show(String(value));
      return;
    }
    let c: number;
    try {
      c = await clamp(n);
    } catch {
      show(String(value));
      return;
    }
    show(String(c));
    if (c !== value) onCommit(c);
  };

  const valid = parse(text) !== null;

  return (
    <TextField
      id={id}
      label={label}
      type="number"
      slotProps={{ htmlInput: { min: 1, max, step: 1 } }}
      value={text}
      disabled={disabled}
      error={!valid}
      helperText={valid ? undefined : `Enter a whole number from 1 to ${max.toLocaleString()}`}
      onChange={(e) => show(e.target.value)}
      onBlur={() => void commit()}
      onKeyDown={(e) => {
        if (e.key === 'Enter') void commit();
      }}
      fullWidth
    />
  );
}
