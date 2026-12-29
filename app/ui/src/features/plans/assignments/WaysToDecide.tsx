import { Radio, Stack } from "@mantine/core";

/** One way a group of agents comes to a decision, with what it means in one line. */
export interface WayToDecide<V extends string> {
  readonly value: V;
  readonly name: string;
  readonly says: string;
  /** It cannot be chosen now. */
  readonly disabled: boolean;
}

/** The ways a group of agents can decide, all in sight, each with the line that explains it. */
export const WaysToDecide = <V extends string>({ label, ways, value, error, disabled, onChange }: Readonly<{
  label: string;
  ways: readonly WayToDecide<V>[];
  /** The way chosen; null while what is written names none. */
  value: V | null;
  error?: string | undefined;
  disabled: boolean;
  onChange: (value: V) => void;
}>) => (
  <Radio.Group
    size="xs"
    label={label}
    value={value}
    error={error}
    onChange={(picked) => { const way = ways.find((each) => each.value === picked); if (way !== undefined && way.value !== value) onChange(way.value); }}
  >
    <Stack gap={6} pt={6}>
      {ways.map((way) => <Radio key={way.value} size="xs" value={way.value} label={way.name} description={way.says} disabled={disabled || way.disabled} />)}
    </Stack>
  </Radio.Group>
);
