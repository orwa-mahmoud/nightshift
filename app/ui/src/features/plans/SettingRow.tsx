import type { ShiftChoice } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Group, NumberInput, Stack, Text } from "@mantine/core";
import { type ReactNode, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

/** A whole number that is saved when the person leaves the field or presses Enter. */
export const Count = ({ label, value, unit, min = 1, onSave }: Readonly<{ label: string; value: number; unit: string; min?: number; onSave: (value: number) => void }>) => {
  const [typed, setTyped] = useState<number | string>(value);
  useEffect(() => { setTyped(value); }, [value]);
  const save = () => {
    const next = Number(typed);
    if (!Number.isInteger(next) || next < min) setTyped(value);
    else if (next !== value) onSave(next);
  };
  return (
    <NumberInput
      aria-label={label}
      size="xs"
      w={120}
      min={min}
      allowDecimal={false}
      allowNegative={false}
      value={typed}
      suffix={` ${unit}`}
      onChange={setTyped}
      onBlur={save}
      onKeyDown={(event) => { if (event.key === "Enter") { event.preventDefault(); save(); } }}
    />
  );
};

/** One choice about a shift: its control, what it does, and where it comes from. */
export const SettingRow = ({ label, choice, says, children }: Readonly<{ label: string; choice: ShiftChoice<unknown>; says: string; children: ReactNode }>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  return (
    <Stack gap={4} data-testid="shift-setting" data-source={choice.source}>
      <Text size="sm" fw={500}>
        {label}
      </Text>
      <Group gap="xs">{children}</Group>
      <Text size="xs" c="dimmed">
        {/* A value nobody set needs no origin. */}
        {says}
        {choice.source !== "built-in" && ` ${t(`shift.source.${choice.source}`)}`}
      </Text>
    </Stack>
  );
};
