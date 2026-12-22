import type { ShiftChoice } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Group, NumberInput, Stack, Text } from "@mantine/core";
import { type ReactNode, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

/** A whole number that is saved when the person leaves the field or presses Enter. One that cannot be saved stays as it was typed, with what to type. */
export const Count = ({ label, value, unit, min = 1, saving, onSave }: Readonly<{
  label: string;
  value: number;
  unit: string;
  min?: number;
  /** A change is on its way. */
  saving: boolean;
  onSave: (value: number) => void;
}>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const [typed, setTyped] = useState<number | string>(value);
  const [refused, setRefused] = useState(false);
  /** The number on its way, so leaving the field after Enter does not send it a second time. */
  const sent = useRef<number | null>(null);
  useEffect(() => { setTyped(value); setRefused(false); }, [value]);
  useEffect(() => { if (!saving) sent.current = null; }, [saving]);
  const save = () => {
    const next = typed === "" ? Number.NaN : Number(typed);
    const isRefused = !Number.isInteger(next) || next < min;
    setRefused(isRefused);
    if (isRefused || next === value || next === sent.current) return;
    sent.current = next;
    onSave(next);
  };
  return (
    <NumberInput
      aria-label={label}
      size="xs"
      w={120}
      min={min}
      clampBehavior="none"
      allowDecimal={false}
      allowNegative={false}
      value={typed}
      suffix={` ${unit}`}
      error={refused ? t("shift.countNeeded", { min }) : undefined}
      onChange={(next) => { setTyped(next); setRefused(false); }}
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
