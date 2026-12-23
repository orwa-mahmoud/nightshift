import type { ShiftChoice } from "@contracts/plans";
import { NAMESPACES } from "@core/constants";
import { Group, NumberInput, Stack, Text } from "@mantine/core";
import { isWholeWithin, useSavedNumber } from "@shared/hooks/use-saved-number";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";

/** A whole number that is saved when the person leaves the field or presses Enter. One that cannot be saved stays as it was typed, with what to type. */
export const Count = ({ label, value, unit, min = 1, max, autoFocus = false, saving, onSave }: Readonly<{
  label: string;
  value: number;
  unit: string;
  min?: number;
  /** The most it can be; left out, there is no most. */
  max?: number;
  /** Takes the focus as it appears, when it stands where another field had it. */
  autoFocus?: boolean;
  /** A change is on its way. */
  saving: boolean;
  onSave: (value: number) => void;
}>) => {
  const { t } = useTranslation(NAMESPACES.plans);
  const { typed, refused, type, save, leave } = useSavedNumber({ value, saving, takes: isWholeWithin(min, max), onSave });
  const needed = max === undefined ? t("shift.countNeeded", { min }) : t("shift.countWithin", { min, max });
  return (
    <NumberInput
      aria-label={label}
      size="xs"
      w={120}
      min={min}
      {...(max === undefined ? {} : { max })}
      autoFocus={autoFocus}
      clampBehavior="none"
      allowDecimal={false}
      allowNegative={false}
      value={typed}
      suffix={` ${unit}`}
      error={refused ? needed : undefined}
      onChange={type}
      onBlur={leave}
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
        {choice.source !== "built-in" && (
          <>
            {" "}
            {t(`shift.source.${choice.source}`)}
          </>
        )}
      </Text>
    </Stack>
  );
};
